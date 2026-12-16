// The map's style must be one MapLibre accepts: a rule it rejects leaves the
// whole map blank on the phone (Dec 16: two road widths broke it).
// Run: node scripts/check-map-style.mjs (needs @maplibre/maplibre-gl-style-spec).
import { validateStyleMin } from '@maplibre/maplibre-gl-style-spec';
import fs from 'node:fs';

const path = new URL('../apps/android/app/src/main/assets/map/style.json', import.meta.url);
const errors = validateStyleMin(JSON.parse(fs.readFileSync(path, 'utf8')));
for (const e of errors) console.error(e.message);
console.log(errors.length ? `${errors.length} problem(s) in the map style` : 'Map style: valid');
process.exit(errors.length ? 1 : 0);
