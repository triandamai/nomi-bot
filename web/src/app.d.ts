import type { Language } from '#lib/i18n/index.ts';
import type { Theme } from '#lib/look.ts';

declare global {
	namespace App {
		interface Locals {
			signedIn: boolean;
			language: Language;
			theme: Theme;
		}
	}
}
