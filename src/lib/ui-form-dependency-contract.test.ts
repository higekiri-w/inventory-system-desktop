import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const REPO_ROOT = process.cwd();
const TARGET_WRAPPERS = [
  "src/components/ui/dropdown-menu.tsx",
  "src/components/ui/form.tsx",
  "src/components/ui/radio-group.tsx",
] as const;
const RETIRED_DIRECT_DEPENDENCIES = ["@hookform/resolvers", "react-hook-form"] as const;
const ACTIVE_DIRECT_DEPENDENCIES = ["radix-ui", "zod"] as const;
const ROOT_DIRECT_DEPENDENCY_SECTIONS = [
  "dependencies",
  "devDependencies",
  "optionalDependencies",
  "peerDependencies",
] as const;

type RootDirectDependencySection = (typeof ROOT_DIRECT_DEPENDENCY_SECTIONS)[number];

interface PackageManifest {
  dependencies?: Record<string, string>;
  devDependencies?: Record<string, string>;
  optionalDependencies?: Record<string, string>;
  peerDependencies?: Record<string, string>;
}

interface PackageLock {
  packages?: Record<string, PackageManifest>;
}

function readManifest(): PackageManifest {
  return JSON.parse(readFileSync(join(REPO_ROOT, "package.json"), "utf8")) as PackageManifest;
}

function readLockfile(): PackageLock {
  return JSON.parse(readFileSync(join(REPO_ROOT, "package-lock.json"), "utf8")) as PackageLock;
}

function expectRetiredDependenciesAbsent(
  root: PackageManifest,
  section: RootDirectDependencySection,
): void {
  const dependencies = root[section] ?? {};

  for (const dependency of RETIRED_DIRECT_DEPENDENCIES) {
    expect(dependencies, `${section}:${dependency}`).not.toHaveProperty(dependency);
  }
}

describe("UI-11a UI-FORM-D1 dependency contract", () => {
  it("keeps each unused UI wrapper retired", () => {
    for (const repoPath of TARGET_WRAPPERS) {
      expect(existsSync(join(REPO_ROOT, repoPath)), repoPath).toBe(false);
    }
  });

  it("keeps retired dependencies out of every manifest root dependency section", () => {
    const manifest = readManifest();

    for (const section of ROOT_DIRECT_DEPENDENCY_SECTIONS) {
      expectRetiredDependenciesAbsent(manifest, section);
    }
  });

  it("keeps retired dependencies out of every lockfile root dependency section", () => {
    const lockfile = readLockfile();
    const lockfileRoot = lockfile.packages?.[""] ?? {};

    for (const section of ROOT_DIRECT_DEPENDENCY_SECTIONS) {
      expectRetiredDependenciesAbsent(lockfileRoot, section);
    }
  });

  it("preserves active Zod and radix-ui direct dependencies", () => {
    const manifest = readManifest();

    for (const dependency of ACTIVE_DIRECT_DEPENDENCIES) {
      expect(manifest.dependencies, dependency).toHaveProperty(dependency);
    }
  });
});
