const LARGEST_SIDE = 512;
const LARGEST = 200 * 1000;
/** Decoding a very large picture could stop the page. */
const LARGEST_FILE = 50 * 1024 * 1024;

/** A small JPEG of a picture, the right way up. Null for anything else. */
export async function previewOf(file: File): Promise<Uint8Array<ArrayBuffer> | null> {
	if (!/^image\/(jpeg|png|gif|webp)$/.test(file.type) || file.size > LARGEST_FILE) return null;
	try {
		const picture = await createImageBitmap(file);
		const scale = Math.min(1, LARGEST_SIDE / Math.max(picture.width, picture.height));
		const canvas = document.createElement('canvas');
		canvas.width = Math.max(1, Math.round(picture.width * scale));
		canvas.height = Math.max(1, Math.round(picture.height * scale));
		const pen = canvas.getContext('2d')!;
		// JPEG has nothing for what is see-through, and would make it black.
		pen.fillStyle = 'white';
		pen.fillRect(0, 0, canvas.width, canvas.height);
		pen.imageSmoothingQuality = 'high';
		pen.drawImage(picture, 0, 0, canvas.width, canvas.height);
		picture.close();
		for (const quality of [0.8, 0.6, 0.4, 0.2]) {
			const small = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', quality));
			if (small && small.size <= LARGEST) return new Uint8Array(await small.arrayBuffer());
		}
	} catch {
		// Not really a picture.
	}
	return null;
}
