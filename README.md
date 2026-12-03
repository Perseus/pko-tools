# PKO Tools

PKO Tools is the desktop workbench for original Tales of Pirates client assets. Open it when you need to inspect a source asset, convert one, or compare it with its Unity copy. For a gameplay or UI change that uses assets already in Unity, start in the Unity client project.

> **Note:** The tool is currently in *alpha*. The character roundtrip path preserves PKO-specific metadata in glTF extras so exported assets can be imported back into `.lab`, `.lgo`, and texture files. Main multi-part player characters are covered by byte-identical and real-client runtime verification.

---

## Open the workbench

On the shared development PC, open the installed workbench from this repository:

```powershell
.\scripts\Open-PkoTools.ps1
```

The launcher opens `F:\Projects\PKO-workbench\PKO Tools.exe` with the same project list as the development app. PKO Tools reads the `state` folder relative to its working directory. Opening the executable directly can show a different project list. Add `-Check` to print the executable, state directory and project database count without opening a window. Use `-Executable` for a different install location.

To work on the tool itself, run `pnpm install` once in this repository, then `pnpm tauri dev`. This opens the desktop app with hot reload. The shorter `pnpm dev` command starts only the web frontend. Run `pnpm test:run` for frontend tests or `pnpm build` for a type check and production frontend build.

For a quick edit, pass one test file to Vitest. For example, `pnpm exec vitest run src/features/map/__tests__/MapWorkbench.test.tsx` runs the map workbench controls in isolation. The full suite also starts headless browsers to render effect samples.

On first launch, create a project and select the original client folder containing the game assets. A workbench project remembers that folder. The Characters browser also needs the decompiled `scripts/table/CharacterInfo.txt` in the selected client.

| What you want to inspect | Where to go |
| --- | --- |
| Character models, animations and glTF roundtrips | Characters |
| PKO visual effects | Effects |
| Item assets | Items |
| Equipment glow previews | Forge Glows |
| Source maps and their Unity import | Maps |
| Building models and glTF exports | Buildings |

### Bring a source map into Unity

Open the `pko-client` project in Unity and leave Play mode. In the workbench, select the source map under **Maps** and click **Import into Unity**. If the editor is compiling, wait for it to finish. If the workbench cannot locate the project, set `PKO_UNITY_PROJECT` to its folder and restart the workbench.

After import, **Playtest** asks for a packaged Windows player. It logs in with the test character and checks that the packaged terrain, building placements and effect placements match the import. **View frame** shows the gameplay camera after map entry. This workflow updates client assets. Server-side placements require a separate publishing workflow.

## Character tools

- **Exporting to glTF**
  Convert character models—including mesh parts, animations, and texture data—into a glTF file. Use the PKO-native export for exact roundtrips, or the Standard Y-up export for editing in Blender and other glTF tools.

- **Importing from glTF**
  Re-import modified glTF files to regenerate the required character assets for in-game rendering (i.e., `.lab` for animations, `.lgo` for meshes, and `.bmp` for textures). The import wizard stages files, supports multi-part characters, and can install or replace files in the selected client.

- **In-tool preview**
  View a list of characters from your client’s `CharacterInfo.txt`, inspect models, and preview animations directly within the tool.

---

## Usage Guide

### Kaitai Scaffold

- The repository now includes shared Kaitai specs under `formats/`:
  - `pko_lmo.ksy`
  - `pko_lgo.ksy`
  - `pko_map.ksy`
  - `terrain_info.ksy`
- Sync specs from `../pko-map-lab/formats`:
  - `pnpm kaitai:sync`
- Rust Kaitai codegen runs from `src-tauri/build.rs` during Cargo builds.
  - Source specs: `../formats`
  - Generated output: `src-tauri/gen/kaitai`
  - Optional env overrides:
    - `KSC_BIN=/path/to/ksc`
    - `PKO_KAITAI_BUILD=0` (skip regeneration, use checked-in generated files)
- Runtime parser scaffold switch for LMO loading:
  - `PKO_LMO_PARSER=native` (default)
  - `PKO_LMO_PARSER=kaitai` (currently scaffold fallback to native parser)

### Exporting assets to glTF

- In the character or building tools, click the **"Export to glTF"** button.
- The tool will generate a `.glTF` file that contains the asset mesh, animation, and texture data supported by that tool.
- Character exports are saved to `pko-tools/exports/gltf` inside the selected game client folder.
- Maps are edited and exported through their native PKO client/server formats rather than glTF.
- **PKO native:** Best for exact `LGO/LAB -> glTF -> LGO/LAB` roundtrips.
- **Standard Y-up:** Best for editor workflows. PKO coordinate and source-byte metadata is kept in glTF extras for import.
- **Editing in Blender:**  
  When exporting from Blender, ensure the following settings are applied:
  1. **Animation:** Turn **"Sampling animations"** **OFF**.
  2. **Data > Armature:** Turn **"Remove Armature Object"** **ON**.
  3. **Include > Data:** Turn **"Custom Properties"** **ON**.

### Importing from glTF

- Click the **"Import from glTF"** button.
- Select the modified `.glTF` or `.glb` file.
- Review the mesh analysis and validation report. PKO-native exports show their detected part count and suggested source model ID.
- Provide a **model ID**. For replacing the main player characters, use model IDs `0`, `1`, `2`, or `3`; these correspond to the client rows for Lance, Phyllis, Carsise, and Ami.
- Upon successful import, regenerated assets are staged in `pko-tools/imports/character/` inside the selected client folder.
- Use **Install in Client** or **Replace in Client** from the result step to copy the staged `.lab`, `.lgo`, and texture files into the client asset folders.
- Use the client preflight result to confirm that `CharacterInfo.txt`, LAB, LGO, and referenced textures resolve through the same lookup path used by the PKO client.

### Character runtime QA

The backend test suite includes byte-identical preflight coverage for generated player-character roundtrips. For local real-client proof, run:

```powershell
pnpm verify:character-runtime
```

By default this uses `E:\gamedev\mp-client-source\Client\client`, generates roundtrip assets for Lance, Phyllis, Carsise, and Ami, verifies the generated LAB/LGO/texture files are byte-identical to the golden client files, overlays them into a temporary sandbox, launches the real `GameD.exe startgame editor` path for 20 seconds, and checks client logs for loader errors. The sandbox is written under `tmp\pko-client-runtime\`.

---

## Limitations

- **Model Coverage:**
  - Main multi-part player characters are covered by byte-identical roundtrip tests and the runtime verifier above.
  - Broader monster, apparel, and heavily edited external glTF coverage is still expanding.

- **Clickable Areas:**  
  - The in-game clickable areas (bounding spheres) might be slightly off. These are configurable via bone properties (e.g., "Bounding Spheres") to adjust the radius.

- **Coverage:**  
  - Not all monsters have been thoroughly tested. If you encounter issues with specific models, please submit a bug report with details.

---

## Reporting Issues

If you encounter any bugs or have questions regarding the tool, please file an issue in the repository. Detailed bug reports (including model specifics and steps to reproduce) will help improve the tool.

---

## Additional Notes

- **Code Status:**  
  The codebase is in active development and may be refactored. Contributions for code cleanup and improvements are appreciated.

- **Platform Trust:**  
  You might see an "untrusted" warning on Windows installations. This is due to the current unsigned status of the application, and it will be addressed in future updates.

---
