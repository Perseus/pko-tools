import { useEffect, useState } from "react";
import { useAtomValue } from "jotai";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { invokeTimed } from "@/commands/invokeTimed";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { currentProjectAtom } from "@/store/project";

type ImportResult = {
  map: string;
  status: "unchanged" | "imported";
  elapsedMs: number;
  placements: number;
  terrainSha256: string;
  buildingsSha256: string;
  effectsSha256: string;
};

const playerPreference = "pko.workbench.unityPlayer";

function MapActions({ map, projectId }: { map: string; projectId: string }) {
  const [receipt, setReceipt] = useState<ImportResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState(false);
  const [frame, setFrame] = useState<{ path: string; image: string } | null>(null);
  const [player, setPlayer] = useState(() => localStorage.getItem(playerPreference) ?? "");
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    if (!busy) return;
    const start = performance.now();
    const timer = window.setInterval(() => setSeconds(Math.floor((performance.now() - start) / 1000)), 1000);
    return () => window.clearInterval(timer);
  }, [busy]);

  async function choosePlayer() {
    const file = await open({ title: "Choose the Windows development player", filters: [{ name: "PKO.exe", extensions: ["exe"] }] });
    if (typeof file === "string") {
      localStorage.setItem(playerPreference, file);
      setPlayer(file);
      return file;
    }
    return "";
  }

  async function run(test: boolean) {
    setBusy(true);
    setError(false);
    setSeconds(0);
    setFrame(null);
    const started = performance.now();
    try {
      if (test && receipt) {
        const exe = player || await choosePlayer();
        if (!exe) { setMessage(""); return; }
        setMessage("Checking the packaged map and logging in…");
        const result = await invokeTimed<{ frame: string; image: string; elapsedMs: number; character: string }>("playtest_unity_map", {
          mapName: map, player: exe, terrainHash: receipt.terrainSha256,
          buildingsHash: receipt.buildingsSha256, effectsHash: receipt.effectsSha256,
        });
        setFrame({ path: result.frame, image: result.image });
        setMessage(`${result.character} entered ${map} in ${(result.elapsedMs / 1000).toFixed(1)} s.`);
      } else {
        setReceipt(null);
        setMessage(`Checking ${map} in the Unity editor…`);
        const result = await invokeTimed<ImportResult>("import_map_into_unity", { projectId, mapName: map });
        setReceipt(result);
        const status = result.status === "unchanged" ? "Up to date" : "Imported";
        const seconds = ((performance.now() - started) / 1000).toFixed(2);
        setMessage(`${status} · ${seconds} s · ${result.placements.toLocaleString()} building placements`);
      }
    } catch (e) {
      setError(true);
      setMessage(String(e));
    } finally { setBusy(false); }
  }

  async function fileAction(action: () => Promise<unknown>) {
    try { await action(); } catch (e) { setError(true); setMessage(String(e)); }
  }

  return <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 px-3 pt-2 text-xs">
    <Button size="sm" variant="outline" disabled={busy} onClick={() => void run(false)}>Import into Unity</Button>
    <Button size="sm" variant="outline" disabled={busy || !receipt} title="Log in with the test character and check this map in a packaged player" onClick={() => void run(true)}>Playtest</Button>
    {player && <button className="underline text-muted-foreground" disabled={busy} onClick={() => void fileAction(choosePlayer)}>Change player</button>}
    {frame && <Dialog>
      <DialogTrigger asChild><Button size="sm" variant="outline">View frame</Button></DialogTrigger>
      <DialogContent className="w-[90vw] max-w-5xl">
        <DialogHeader><DialogTitle>{map} in the test player</DialogTitle>
          <DialogDescription>The packaged terrain, building placements and effect placements match this import.</DialogDescription>
        </DialogHeader>
        <img src={frame.image} alt={`Gameplay camera after entering ${map}`} className="max-h-[70vh] w-full object-contain" />
        <button className="justify-self-start text-xs underline" onClick={() => void fileAction(() => revealItemInDir(frame.path))}>Show file</button>
      </DialogContent>
    </Dialog>}
    <span role="status" aria-live="polite" className={error ? "break-all text-destructive" : "text-muted-foreground"}>{message}</span>
    {busy && seconds > 0 && <span aria-hidden="true" className="tabular-nums text-muted-foreground">{seconds} s</span>}
  </div>;
}

export default function UnityMapActions({ map }: { map: string }) {
  const project = useAtomValue(currentProjectAtom);
  return project ? <MapActions key={JSON.stringify([project.id, map])} projectId={project.id} map={map} /> : null;
}
