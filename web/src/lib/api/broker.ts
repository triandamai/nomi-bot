import { reads } from './client.ts';
import { Live } from './live.svelte.ts';
import { Realtime } from '$proto/realtime_pb.ts';

/** Live updates through the broker, with the MQTT library loaded only when a tab needs it. */
export async function brokerLive(): Promise<Live> {
	const { default: mqtt } = await import('mqtt');
	return new Live({
		channel: 'live',
		locks: navigator.locks,
		token: () => reads(Realtime, fetch).token({}),
		connect(token, hear, lost) {
			const client = mqtt.connect(token.webUrl, {
				clientId: token.clientId,
				username: 'browser',
				password: token.token,
				protocolVersion: 4,
				keepalive: 30,
				connectTimeout: 10_000,
				// `Live` does this itself, with a new token.
				reconnectPeriod: 0,
			});
			client.on('message', (topic) => hear(topic.startsWith('workspace/') ? 'changes' : 'account'));
			client.on('close', lost);
			client.on('error', lost);
			const ready = new Promise<void>((done) => {
				client.on('connect', () => client.subscribe(token.topics, { qos: 1 }, (error) => (error ? lost() : done())));
			});
			return { ready, close: () => client.end(true) };
		},
	});
}
