import { create, fromBinary, toBinary, type DescMessage, type DescService, type MessageInitShape, type MessageShape } from '@bufbuild/protobuf';
import { ErrorBodySchema } from '$proto/common_pb.ts';

export const PROTOBUF = 'application/x-protobuf';

/** Why the server said no. The screen turns the key into words with `reason`. */
export class Refused extends Error {
	constructor(
		readonly key: string,
		/** The input that is wrong, if it is one. */
		readonly field?: string,
	) {
		super(key);
	}
}

type Methods = DescService['method'];
/** A typed function for each method of a service. */
export type Client<S extends DescService> = {
	[Name in keyof S['method']]: S['method'][Name] extends { input: infer I extends DescMessage; output: infer O extends DescMessage }
		? (request: MessageInitShape<I>) => Promise<MessageShape<O>>
		: never;
};

async function answer(fetch: typeof globalThis.fetch, url: string, body: BodyInit, id?: string): Promise<Uint8Array> {
	const headers: Record<string, string> = { 'content-type': PROTOBUF };
	if (id) headers['x-command-id'] = id;
	let response;
	let bytes;
	try {
		response = await fetch(url, { method: 'POST', headers, body });
		bytes = new Uint8Array(await response.arrayBuffer());
	} catch {
		throw new Refused('offline');
	}
	if (response.ok) return bytes;
	let error;
	try {
		error = fromBinary(ErrorBodySchema, bytes);
	} catch {
		// Something between here and the server answered.
	}
	throw new Refused(error?.key || (response.status > 501 ? 'offline' : 'other'), error?.details.field);
}

function client<S extends DescService>(service: S, send: (url: string, body: BodyInit) => Promise<Uint8Array>): Client<S> {
	// `order_items` in `foundation.order_items.v1.OrderItems`
	const feature = service.typeName.split('.').at(-3)!;
	const methods = Object.entries(service.method as Methods).map(([name, method]) => [
		name,
		async (request: Record<string, unknown>) => {
			const body = toBinary(method.input, create(method.input, request)) as BodyInit;
			return fromBinary(method.output, await send(`/api/${feature}/${method.name}`, body));
		},
	]);
	return Object.fromEntries(methods);
}

/** For asking, with the `fetch` of a `load` function, so the server can answer the first time. */
export const reads = <S extends DescService>(service: S, fetch: typeof globalThis.fetch): Client<S> =>
	client(service, (url, body) => answer(fetch, url, body));

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** For changing something. It is sent again when no answer came, and the server still does it once. */
export function writes<S extends DescService>(
	service: S,
	{ fetch = globalThis.fetch, pauses = [500, 1500] }: { fetch?: typeof globalThis.fetch; pauses?: number[] } = {},
): Client<S> {
	return client(service, async (url, body) => {
		const id = crypto.randomUUID();
		for (const wait of pauses) {
			try {
				return await answer(fetch, url, body, id);
			} catch (error) {
				if (!(error instanceof Refused) || error.key !== 'offline') throw error;
				await pause(wait);
			}
		}
		return answer(fetch, url, body, id);
	});
}
