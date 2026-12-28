import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const UI_ROOT = fileURLToPath(new URL(".", import.meta.url));

function readManifest() {
  const lines = readFileSync(resolve(UI_ROOT, "manifest.txt"), "utf8").split(/\r?\n/);
  const assets = {};
  for (const raw of lines) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const [kind, relative] = line.split(/\s+/);
    if (!kind || !relative) throw new Error(`invalid UI manifest line: ${raw}`);
    if (relative.startsWith("/") || relative.includes("..")) {
      throw new Error(`UI manifest path escapes ui/: ${relative}`);
    }
    (assets[kind] ||= []).push(relative);
  }
  return assets;
}

export const UI_ASSETS = readManifest();

export function readUiAsset(kind, root = UI_ROOT) {
  if (!Object.prototype.hasOwnProperty.call(UI_ASSETS, kind)) {
    throw new Error(`unknown UI asset kind: ${kind}`);
  }
  return UI_ASSETS[kind].map(file => readFileSync(resolve(root, file), "utf8")).join("");
}
