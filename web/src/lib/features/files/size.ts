const MEGABYTE = 1024 * 1024;

/** Such as "2.4 MB", with a comma where the language has one. */
export function sizeText(bytes: number | bigint, language: string): string {
	const size = Number(bytes);
	if (size < MEGABYTE) return `${Math.max(1, Math.ceil(size / 1024))} kB`;
	const megabytes = new Intl.NumberFormat(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
	return `${megabytes.format(size / MEGABYTE)} MB`;
}
