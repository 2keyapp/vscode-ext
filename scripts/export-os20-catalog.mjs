#!/usr/bin/env node
// Writes the OS20 AuthZ catalog (actions, scope dimensions, profiles) from
// `@2key/catalog-os20` as JSON for the Rust helper, which bundles it.
//
//   node scripts/export-os20-catalog.mjs <path to 2key-billing-sdks>
//
// The helper uses it only for advisory checks; the OS20 server re-checks.
import { writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const sdks = resolve(process.argv[2] ?? "../2key-billing-sdks");
const entry = join(sdks, "packages/javascript/catalogs/os20/dist/index.js");
const { CATALOG_SEED } = await import(pathToFileURL(entry).href);
const out = new URL("../crates/os20-sidecar/assets/os20-catalog.json", import.meta.url);
// The server assigns generations; the bundled copy is generation 1.
const catalog = { generation: 1, ...CATALOG_SEED };
writeFileSync(out, `${JSON.stringify(catalog, null, "\t")}\n`);
console.log(`wrote ${out.pathname}: ${catalog.actions.length} actions`);
