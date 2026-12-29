// Storage checks every part against its MD5, and browsers don't have it. It only guards against
// broken bytes, not against people.

const SHIFTS = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
const SINES = Int32Array.from({ length: 64 }, (_, at) => Math.floor(Math.abs(Math.sin(at + 1)) * 2 ** 32));

export function md5(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
	const state = Int32Array.of(0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);
	const whole = bytes.length - (bytes.length % 64);
	const rest = bytes.length - whole;
	const end = new Uint8Array(rest < 56 ? 64 : 128);
	end.set(bytes.subarray(whole));
	end[rest] = 0x80;
	const size = new DataView(end.buffer);
	size.setUint32(end.length - 8, (bytes.length * 8) >>> 0, true);
	size.setUint32(end.length - 4, Math.floor(bytes.length / 2 ** 29), true);

	mix(state, new DataView(bytes.buffer, bytes.byteOffset, whole));
	mix(state, size);
	const result = new DataView(new ArrayBuffer(16));
	state.forEach((word, at) => result.setInt32(at * 4, word, true));
	return new Uint8Array(result.buffer);
}

function mix(state: Int32Array, blocks: DataView) {
	const words = new Int32Array(16);
	for (let block = 0; block < blocks.byteLength; block += 64) {
		for (let at = 0; at < 16; at++) words[at] = blocks.getInt32(block + at * 4, true);
		let a = state[0]!;
		let b = state[1]!;
		let c = state[2]!;
		let d = state[3]!;
		for (let at = 0; at < 64; at++) {
			const round = at >> 4;
			let mixed;
			let word;
			if (round === 0) [mixed, word] = [(b & c) | (~b & d), at];
			else if (round === 1) [mixed, word] = [(d & b) | (~d & c), (5 * at + 1) & 15];
			else if (round === 2) [mixed, word] = [b ^ c ^ d, (3 * at + 5) & 15];
			else [mixed, word] = [c ^ (b | ~d), (7 * at) & 15];
			const sum = (a + mixed + SINES[at]! + words[word]!) | 0;
			const shift = SHIFTS[round * 4 + (at & 3)]!;
			a = d;
			d = c;
			c = b;
			b = (b + ((sum << shift) | (sum >>> (32 - shift)))) | 0;
		}
		state[0] = (state[0]! + a) | 0;
		state[1] = (state[1]! + b) | 0;
		state[2] = (state[2]! + c) | 0;
		state[3] = (state[3]! + d) | 0;
	}
}

export const base64 = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes));
