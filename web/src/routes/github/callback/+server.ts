import { finishGithub } from '#lib/server/auth.ts';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = (event) => finishGithub(event, event.url.searchParams, event.request.headers.get('user-agent') ?? '');
