import { fireEvent, render, screen } from "@testing-library/react";
import { createStore, Provider } from "jotai";
import { beforeEach, expect, it, vi } from "vitest";
import { currentProjectAtom } from "@/store/project";
import { invokeTimed } from "@/commands/invokeTimed";
import UnityMapActions from "../UnityMapActions";

vi.mock("@/commands/invokeTimed", () => ({ invokeTimed: vi.fn() }));

function renderActions() {
  const store = createStore();
  store.set(currentProjectAtom, { id: "pilot", name: "Pilot", projectDirectory: "C:/fixtures" });
  return render(<Provider store={store}><UnityMapActions map="garner" /></Provider>);
}

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
});

it("only enables a playtest for a successful import and shows the returned camera frame", async () => {
  localStorage.setItem("pko.workbench.unityPlayer", "C:/player/PKO.exe");
  vi.mocked(invokeTimed).mockResolvedValueOnce({
    map: "garner", status: "unchanged", placements: 20, terrainSha256: "a", buildingsSha256: "b", effectsSha256: "c",
  }).mockResolvedValueOnce({ frame: "frame.png", image: "data:image/png;base64,abc", elapsedMs: 1200, character: "Pilot" });
  renderActions();
  const play = screen.getByRole("button", { name: "Playtest" });
  expect(play).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Import into Unity" }));
  await screen.findByText(/Up to date/);
  fireEvent.click(play);
  fireEvent.click(await screen.findByRole("button", { name: "View frame" }));
  expect(screen.getByRole("img", { name: "Gameplay camera after entering garner" })).toHaveAttribute("src", "data:image/png;base64,abc");
  expect(invokeTimed).toHaveBeenLastCalledWith("playtest_unity_map", {
    mapName: "garner", player: "C:/player/PKO.exe", terrainHash: "a", buildingsHash: "b", effectsHash: "c",
  });
});

it("reports the missing input and leaves the map available for another import", async () => {
  vi.mocked(invokeTimed).mockRejectedValueOnce("Missing placement file: garner.obj");
  renderActions();
  fireEvent.click(screen.getByRole("button", { name: "Import into Unity" }));
  await screen.findByText(/garner\.obj/);
  expect(screen.getByRole("button", { name: "Import into Unity" })).toBeEnabled();
  expect(screen.getByRole("button", { name: "Playtest" })).toBeDisabled();
});
