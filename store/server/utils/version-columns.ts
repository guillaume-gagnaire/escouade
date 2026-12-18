import { getTableColumns } from 'drizzle-orm';
import { versions } from '../db/schema';

/**
 * A version's columns but its rendered README and pages (`docs`): what reads many versions at once (the catalogue of the
 * app and of the pages, the search, an author's lists, the review queue) never carries a README; a plugin's page reads
 * the docs of the one version it shows, apart (listing.ts, `docsOf`). ESC-953.
 */
const { docs: _docs, ...columns } = getTableColumns(versions);
export const versionColumns = columns;
