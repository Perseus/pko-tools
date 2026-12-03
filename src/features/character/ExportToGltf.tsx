import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useToast } from "@/hooks/use-toast";
import { selectedCharacterAtom } from "@/store/character";
import { invokeTimed as invoke } from "@/commands/invokeTimed";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useAtomValue } from "jotai";
import { Box, Loader2, Rotate3D } from "lucide-react";
import { useState } from "react";

type ExportCoordinateSpace = "pko_native" | "standard_y_up";
type ExportMode = "native" | "standard-y-up";

interface ExportResult {
  filePath: string;
  folderPath: string;
  coordinateSpace: ExportCoordinateSpace;
  meshCount: number;
  modelParts: string[];
}

const exportModes: {
  id: ExportMode;
  title: string;
  description: string;
  icon: typeof Box;
}[] = [
  {
    id: "native",
    title: "PKO native",
    description: "Exact LGO/LAB roundtrip path",
    icon: Box,
  },
  {
    id: "standard-y-up",
    title: "Standard Y-up",
    description: "For Blender and Y-up editors",
    icon: Rotate3D,
  },
];

function formatCoordinateSpace(space: ExportCoordinateSpace): string {
  return space === "standard_y_up" ? "Standard Y-up" : "PKO native";
}

function formatPartCount(count: number): string {
  return `${count} model part${count === 1 ? "" : "s"}`;
}

export default function ExportToGltf({
  onOpenChange,
  open,
  onExportFinished,
}: {
  onOpenChange: (open: boolean) => void;
  open: boolean;
  onExportFinished: () => void;
}) {
  const selectedCharacter = useAtomValue(selectedCharacterAtom);
  const [isExporting, setIsExporting] = useState(false);
  const [exportMode, setExportMode] = useState<ExportMode>("native");
  const { toast } = useToast();

  const fileName = selectedCharacter?.id;
  const yUp = exportMode === "standard-y-up";

  async function openInExplorer(filePath: string) {
    try {
      await revealItemInDir(filePath);
    } catch (err) {
      console.error("Failed to open folder:", err);
    }
  }

  async function exportGltf() {
    if (!selectedCharacter) {
      return;
    }

    setIsExporting(true);

    try {
      const response = await invoke<ExportResult>("export_to_gltf", {
        characterId: selectedCharacter.id,
        yUp,
      });
      const coordinateSpace = formatCoordinateSpace(response.coordinateSpace);

      toast({
        title: "Exported to glTF",
        description: (
          <div className="flex flex-col gap-1">
            <span>
              Exported {formatPartCount(response.meshCount)} as {coordinateSpace}
            </span>
            <span className="break-all text-xs text-muted-foreground">
              {response.filePath}
            </span>
            <button
              onClick={() => openInExplorer(response.filePath)}
              className="text-xs text-blue-400 hover:text-blue-300 underline text-left cursor-pointer"
            >
              Click to open in Explorer
            </button>
          </div>
        ),
      });
      onExportFinished();
    } catch (err: unknown) {
      toast({
        title: "Error exporting to glTF",
        description: (err as Error).toString(),
        variant: "destructive",
      });
    } finally {
      setIsExporting(false);
    }
  }

  return <Dialog open={open} onOpenChange={onOpenChange}>
    <DialogContent>
      <DialogHeader>
        <DialogTitle> Export {selectedCharacter?.name} to glTF </DialogTitle>
      </DialogHeader>
      <DialogDescription>
        This will create a glTF file called <strong>{fileName}.gltf</strong> in the <strong>pko-tools/exports/gltf</strong> folder
        inside your game client directory.
      </DialogDescription>
      <div className="space-y-2">
        <div className="grid gap-2 sm:grid-cols-2">
          {exportModes.map((mode) => {
            const Icon = mode.icon;
            const active = exportMode === mode.id;

            return (
              <Button
                key={mode.id}
                type="button"
                variant={active ? "default" : "outline"}
                className="h-auto justify-start whitespace-normal px-3 py-3 text-left"
                onClick={() => setExportMode(mode.id)}
                disabled={isExporting}
              >
                <Icon className="mt-0.5 h-4 w-4" />
                <span className="flex min-w-0 flex-col items-start gap-0.5">
                  <span className="text-sm font-medium leading-none">
                    {mode.title}
                  </span>
                  <span className="text-xs font-normal leading-snug opacity-80">
                    {mode.description}
                  </span>
                </span>
              </Button>
            );
          })}
        </div>
        <p className="text-xs text-muted-foreground">
          Standard Y-up exports include restoration metadata for PKO import.
        </p>
      </div>
      <DialogFooter>
        <Button variant="default" onClick={exportGltf} disabled={isExporting || !selectedCharacter}>
          {isExporting ? (
            <>
              <Loader2 className="animate-spin" /> Exporting...
            </>
          ) : (
            "Export"
          )}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
}
