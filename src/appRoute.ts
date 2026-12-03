import { useAtom, useSetAtom } from "jotai";
import { useEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { getCurrentProject, getProjectList } from "./commands/project";
import { currentProjectAtom, projectListAtom } from "./store/project";

export function resolveBootstrapRoute(
  projectCount: number,
  pathname: string,
): string | null {
  if (projectCount === 0 && pathname !== "/project-creator") {
    return "/project-creator";
  }

  if (pathname === "/") {
    return "/characters";
  }

  return null;
}

function readProjects() {
  return Promise.all([getCurrentProject(), getProjectList()]);
}

export function useProjectRouting() {
  const [projects, setProjects] = useAtom(projectListAtom);
  const setCurrent = useSetAtom(currentProjectAtom);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const initialRead = useRef<ReturnType<typeof readProjects> | null>(null);
  const { pathname } = useLocation();
  const navigate = useNavigate();

  useEffect(() => {
    let active = true;
    initialRead.current ??= readProjects();
    initialRead.current.then(([current, list]) => {
      if (active) {
        setCurrent(current);
        setProjects(list);
        setReady(true);
      }
    }).catch((reason) => {
      if (active) setError(String(reason));
    });
    return () => { active = false; };
  }, [setCurrent, setProjects]);

  useEffect(() => {
    if (ready) {
      const target = resolveBootstrapRoute(projects.length, pathname);
      if (target) navigate(target, { replace: true });
    }
  }, [navigate, pathname, projects.length, ready]);
  return error;
}
