import type { MeshAnalysisReport } from "@/types/import";
import { Box, RotateCw, ShieldCheck } from "lucide-react";

export function MeshAnalysisPanel({
  report,
}: {
  report: MeshAnalysisReport | null;
}) {
  if (!report) return null;

  const partCount = report.pko_model_part_count;
  const partText = partCount === 1 ? "1 PKO model part" : `${partCount} PKO model parts`;
  const labText = report.pko_lab_source_preserved ? " with embedded LAB bytes" : "";
  const roundtripHint =
    report.coordinate_space_hint === "pko_native"
      ? {
          title: "PKO native roundtrip",
          detail: `${partText}${labText}.`,
          icon: ShieldCheck,
          accent: "text-green-400",
        }
      : report.coordinate_space_hint === "standard_y_up"
        ? {
            title: "PKO Standard Y-up",
            detail: "Editor-facing glTF will restore to PKO native files on import.",
            icon: RotateCw,
            accent: "text-sky-400",
          }
        : {
            title: "Standard glTF",
            detail: "Import will convert editor coordinates into PKO native files.",
            icon: Box,
            accent: "text-muted-foreground",
          };
  const RoundtripIcon = roundtripHint.icon;

  const stats = [
    { label: "Vertices", value: report.vertex_count.toLocaleString() },
    { label: "Triangles", value: report.triangle_count.toLocaleString(), warn: report.triangle_count > 3000 },
    { label: "Materials", value: report.material_count },
    { label: "Subsets", value: report.subset_count, warn: report.subset_count > 16 },
    { label: "Bones", value: report.bone_count, warn: report.bone_count > 25 },
    ...(partCount > 0 ? [{ label: "PKO parts", value: partCount }] : []),
  ];

  const features = [
    { label: "Normals", has: report.has_normals },
    { label: "UVs", has: report.has_texcoords },
    { label: "Colors", has: report.has_vertex_colors },
    { label: "Skinning", has: report.has_skinning },
  ];

  return (
    <div className="space-y-3">
      <div className="flex items-start gap-3 rounded border bg-muted/30 px-3 py-2">
        <RoundtripIcon className={`mt-0.5 h-4 w-4 shrink-0 ${roundtripHint.accent}`} />
        <div className="min-w-0">
          <p className="text-sm font-medium">{roundtripHint.title}</p>
          <p className="text-xs text-muted-foreground">{roundtripHint.detail}</p>
        </div>
      </div>

      <div className="grid grid-cols-3 gap-2">
        {stats.map(({ label, value, warn }) => (
          <div key={label} className="text-center p-2 rounded bg-muted/50">
            <p className={`text-lg font-mono ${warn ? "text-yellow-400" : ""}`}>
              {value}
            </p>
            <p className="text-xs text-muted-foreground">{label}</p>
          </div>
        ))}
      </div>

      <div className="flex gap-3 text-xs">
        {features.map(({ label, has }) => (
          <span
            key={label}
            className={has ? "text-green-400" : "text-muted-foreground"}
          >
            {has ? "✓" : "✗"} {label}
          </span>
        ))}
      </div>
    </div>
  );
}
