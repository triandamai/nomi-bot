/** Lets a page reach the storage of files. Its address is only known when running, so it can't be in `vite.config.ts`. */
export const allowStorage = (policy: string, storage: string): string =>
	storage ? policy.replace(/(^|; ?)(connect-src|img-src) /g, `$1$2 ${storage} `) : policy;
