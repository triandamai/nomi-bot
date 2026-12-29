import { finish } from '#lib/server/google.ts';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = (event) => finish(event, event.url.searchParams, event.request.headers.get('user-agent') ?? '');
