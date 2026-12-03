import { fireEvent, render, screen } from "@testing-library/react";
import { Provider } from "jotai";
import { StrictMode } from "react";
import { Link, MemoryRouter, useLocation } from "react-router";
import { expect, it, vi } from "vitest";
import { useProjectRouting } from "./appRoute";
import { getCurrentProject, getProjectList } from "./commands/project";

vi.mock("./commands/project", () => ({
  getCurrentProject: vi.fn(),
  getProjectList: vi.fn(),
}));

function Navigation() {
  const error = useProjectRouting();
  const { pathname } = useLocation();
  return (
    <>
      <output>{error ?? pathname}</output>
      <Link to="/items">Items</Link>
    </>
  );
}

it("reads saved projects once across startup and workspace navigation", async () => {
  const project = { id: "1", name: "MP", projectDirectory: "C:/game" };
  vi.mocked(getCurrentProject).mockResolvedValue(project);
  vi.mocked(getProjectList).mockResolvedValue([project]);
  render(
    <StrictMode>
      <MemoryRouter>
        <Provider><Navigation /></Provider>
      </MemoryRouter>
    </StrictMode>,
  );
  await screen.findByText("/characters");
  fireEvent.click(screen.getByRole("link", { name: "Items" }));
  await screen.findByText("/items");
  expect(getCurrentProject).toHaveBeenCalledTimes(1);
  expect(getProjectList).toHaveBeenCalledTimes(1);
});

it("reports a failed project read", async () => {
  vi.mocked(getProjectList).mockRejectedValue(new Error("Cannot read project folder"));
  render(
    <MemoryRouter>
      <Provider><Navigation /></Provider>
    </MemoryRouter>,
  );
  await screen.findByText(/Cannot read project folder/);
});
