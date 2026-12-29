import { startGithub } from '#lib/server/auth.ts';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = (event) => startGithub(event, event.url.searchParams);
