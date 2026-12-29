import type { Client } from '#lib/api/client.ts';
import { Refused } from '#lib/api/client.ts';
import type { Accounts } from '$proto/accounts_pb.ts';

/**
 * `sign-in`: email and password. `create`: an email, to get a code for a new account.
 * The others follow a code from an email: alone, with a name and maybe a password, or with a new password.
 */
export type Step = 'sign-in' | 'create' | 'sign-in-code' | 'create-code' | 'reset-code';
export type Button = 'main' | 'code' | 'reset';

/** What this browser is called in the list of devices. */
export function browserName(agent: string): string {
	const browser = /Edg\//.test(agent) ? 'Edge' : /OPR\//.test(agent) ? 'Opera' : /Firefox|FxiOS/.test(agent) ? 'Firefox'
		: /Chrome|CriOS/.test(agent) ? 'Chrome' : /Safari/.test(agent) ? 'Safari' : 'Web';
	const system = /iPhone|iPad/.test(agent) ? 'iOS' : /Android/.test(agent) ? 'Android' : /Mac OS X/.test(agent) ? 'macOS'
		: /Windows/.test(agent) ? 'Windows' : /Linux/.test(agent) ? 'Linux' : '';
	return system ? `${browser}, ${system}` : browser;
}

export class SignIn {
	step = $state<Step>('sign-in');
	email = $state('');
	password = $state('');
	name = $state('');
	code = $state('');
	/** The button that was pressed, while it works. */
	busy = $state<Button | null>(null);
	refused = $state.raw<Refused | null>(null);
	/** Before a new code can be sent. */
	wait = $state(0);
	#countdown: ReturnType<typeof setInterval> | undefined;

	readonly codeStep = $derived(this.step.endsWith('-code'));

	constructor(
		private accounts: Client<typeof Accounts>,
		private language: () => string,
		private device: { name: string; platform: string },
		private done: () => unknown,
		start: Step = 'sign-in',
	) {
		this.step = start;
	}

	/** The main button of the step. */
	go(): Promise<void> {
		if (this.step === 'create') return this.sendCode('create-code', 'main');
		return this.#run('main', async () => {
			const { email, password, device } = this;
			const code = this.code.trim();
			switch (this.step) {
				case 'sign-in':
					await this.accounts.signInWithPassword({ email, password, device });
					break;
				case 'sign-in-code':
					try {
						await this.accounts.signInWithCode({ email, code, device });
					} catch (refused) {
						if (!(refused instanceof Refused) || refused.key !== 'no_account') throw refused;
						// The code still works, so only the name is missing.
						this.step = 'create-code';
						return;
					}
					break;
				case 'create-code':
					try {
						await this.accounts.signUp({ email, code, name: this.name, password: password || undefined, device });
					} catch (refused) {
						if (!(refused instanceof Refused) || refused.key !== 'account_exists') throw refused;
						// The code proves the address is theirs.
						await this.accounts.signInWithCode({ email, code, device });
					}
					break;
				case 'reset-code':
					await this.accounts.resetPassword({ email, code, newPassword: password, device });
			}
			await this.done();
		});
	}

	sendCode(next: Step, button: Button): Promise<void> {
		return this.#run(button, async () => {
			const sent = await this.accounts.sendCode({ email: this.email, language: this.language() });
			this.step = next;
			this.code = this.password = '';
			this.wait = sent.nextCodeInSeconds;
			this.stop();
			this.#countdown = setInterval(() => {
				if (--this.wait <= 0) this.stop();
			}, 1000);
		});
	}

	show(step: 'sign-in' | 'create') {
		this.step = step;
		this.code = this.password = this.name = '';
		this.refused = null;
	}

	stop() {
		clearInterval(this.#countdown);
	}

	async #run(button: Button, work: () => Promise<void>) {
		if (this.busy) return;
		this.busy = button;
		this.refused = null;
		try {
			await work();
		} catch (error) {
			this.refused = error instanceof Refused ? error : new Refused('other');
		} finally {
			this.busy = null;
		}
	}
}
