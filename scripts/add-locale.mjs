#!/usr/bin/env node
/**
 * Scaffolds a new locale under locales/<code>/ by copying the English message
 * files, then registers it in locales/languages.json.
 *
 * Usage: node scripts/add-locale.mjs <code> <label> <intl>
 * Example: node scripts/add-locale.mjs ja 日本語 ja-JP
 */
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [code, label, intl] = process.argv.slice(2);
if (!code || !label || !intl) {
  console.error("Usage: node scripts/add-locale.mjs <code> <label> <intl>");
  process.exit(1);
}

const root = new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
const locales = join(root, "locales");
const source = join(locales, "en");
const target = join(locales, code);
const registryPath = join(locales, "languages.json");

if (!existsSync(source)) {
  console.error(`Missing source locale: ${source}`);
  process.exit(1);
}
if (existsSync(target)) {
  console.error(`Locale already exists: ${target}`);
  process.exit(1);
}

mkdirSync(target, { recursive: true });
for (const file of readdirSync(source)) {
  if (file.endsWith(".json")) cpSync(join(source, file), join(target, file));
}

const registry = JSON.parse(readFileSync(registryPath, "utf8"));
if (registry.some((item) => item.code === code)) {
  console.error(`Locale already registered: ${code}`);
  process.exit(1);
}
registry.push({ code, label, intl });
writeFileSync(registryPath, `${JSON.stringify(registry, null, 2)}\n`, "utf8");
console.log(`Created locales/${code} and registered ${label} (${code}).`);
console.log("Translate the copied JSON files, then rebuild the launcher.");
