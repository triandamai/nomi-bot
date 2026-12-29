import { create, toBinary } from '@bufbuild/protobuf';
import type { DescService } from '@bufbuild/protobuf';
import { expect, test } from 'vitest';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { ProjectSchema, Projects } from '$proto/projects_pb.ts';
import { Refused, reads, writes } from './client.ts';

const project = () => new Response(toBinary(ProjectSchema, create(ProjectSchema, { name: 'Launch Plan' })));

function server(...answers: (() => Response)[]) {
	const ids: (string | null)[] = [];
	const urls: string[] = [];
	const fetch = (async (url: string, init: RequestInit) => {
		ids.push(new Headers(init.headers).get('x-command-id'));
		urls.push(url);
		return (answers.length > 1 ? answers.shift()! : answers[0]!)();
	}) as typeof globalThis.fetch;
	return { fetch, ids, urls };
}
const refusal = (status: number, key: string, details = {}) => () =>
	new Response(toBinary(ErrorBodySchema, create(ErrorBodySchema, { key, details })), { status });
const lost = () => {
	throw new TypeError('no connection');
};

test('a read has an address, an answer and no command id', async () => {
	const { fetch, ids, urls } = server(project);
	expect((await reads(Projects, fetch).create({ name: 'Launch Plan' })).name).toBe('Launch Plan');
	expect([ids, urls]).toEqual([[null], ['/api/projects/Create']]);
});

test('a feature with two words keeps its name in the address', async () => {
	const { fetch, urls } = server(project);
	const orderItems = { ...Projects, typeName: 'foundation.order_items.v1.OrderItems' } as unknown as typeof Projects;
	await reads(orderItems satisfies DescService, fetch).list({}).catch(() => {});
	expect(urls).toEqual(['/api/order_items/List']);
});

test('a write that got no answer is sent again with the same id', async () => {
	const { fetch, ids } = server(lost, refusal(503, 'offline'), project);
	await writes(Projects, { fetch, pauses: [0, 0] }).create({ name: 'Launch Plan' });
	expect(ids).toHaveLength(3);
	expect(new Set(ids).size).toBe(1);
	expect(ids[0]).toMatch(/^[0-9a-f-]{36}$/);
});

test('two writes have different ids', async () => {
	const { fetch, ids } = server(project);
	const projects = writes(Projects, { fetch });
	await projects.create({});
	await projects.create({});
	expect(new Set(ids).size).toBe(2);
});

test('a refusal is not sent again, and says which input is wrong', async () => {
	const { fetch, ids } = server(refusal(400, 'name_required', { field: 'name' }));
	const refused = await writes(Projects, { fetch, pauses: [0] }).create({}).catch((error) => error);
	expect(refused).toBeInstanceOf(Refused);
	expect([refused.key, refused.field, ids.length]).toEqual(['name_required', 'name', 1]);
});

test('no connection, and an answer from something in between, become plain reasons', async () => {
	const reason = async (answer: () => Response) =>
		(await reads(Projects, server(answer).fetch).list({}).catch((error) => error)).key;
	expect(await reason(lost)).toBe('offline');
	expect(await reason(() => new Response('<html>Bad gateway', { status: 502 }))).toBe('offline');
	expect(await reason(() => new Response('<html>Oops', { status: 500 }))).toBe('other');
});
