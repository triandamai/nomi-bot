import { forward } from '#lib/server/session.ts';
import type { RequestHandler } from './$types';

export const POST: RequestHandler = (event) => forward(event, event.request, event.params.feature, event.params.method);
