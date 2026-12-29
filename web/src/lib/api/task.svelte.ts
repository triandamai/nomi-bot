import { Refused } from './client.ts';

/** Something a person asked for that takes a moment. One at a time. */
export class Task<Name extends string = 'main'> {
	/** The button that was pressed, while it works. */
	busy = $state<Name | null>(null);
	refused = $state.raw<Refused | null>(null);

	async run(name: Name, work: () => Promise<unknown>): Promise<void> {
		if (this.busy) return;
		this.busy = name;
		this.refused = null;
		try {
			await work();
		} catch (error) {
			const refused = error instanceof Refused ? error : new Refused('other');
			// Everything from here on needs someone who is signed in.
			if (refused.key === 'signed_out') location.assign('/sign-in');
			else this.refused = refused;
		} finally {
			this.busy = null;
		}
	}

	forget() {
		this.refused = null;
	}
}
