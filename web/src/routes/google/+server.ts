import { start } from '#lib/server/google.ts';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = (event) => start(event, event.url.searchParams);
