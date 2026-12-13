import { afterEach, expect, it, vi } from "vite-plus/test";
import { tick } from "svelte";
import { mediaPlayers } from "../media";

vi.mock("../mermaid", () => ({
	renderMermaid: vi.fn(async (source: string) => {
		return `<svg data-source="${source.trim()}"></svg>`;
	}),
}));

const cleanups: (() => void)[] = [];
Object.defineProperty(document, "fonts", { configurable: true, value: new EventTarget() });
afterEach(() => {
	for (const cleanup of cleanups.splice(0)) cleanup();
	vi.restoreAllMocks();
});

async function setup(kind = "audio") {
	const node = document.createElement("article");
	node.innerHTML = `<figure class="content-embed-media"><${kind} controls src="https://example.com/media.mp3" aria-label="Recording"></${kind}><figcaption>Caption</figcaption></figure>`;
	document.body.append(node);
	const media = node.querySelector<HTMLMediaElement>(kind)!;
	let paused = true;
	Object.defineProperty(media, "paused", { configurable: true, get: () => paused });
	Object.defineProperty(media, "duration", { configurable: true, value: 120 });
	const pause = vi.spyOn(media, "pause").mockImplementation(() => {
		paused = true;
		media.dispatchEvent(new Event("pause"));
	});
	const play = vi.spyOn(media, "play").mockImplementation(async () => {
		paused = false;
		media.dispatchEvent(new Event("play"));
	});
	const action = mediaPlayers(node, node.innerHTML);
	cleanups.push(() => {
		action.destroy();
		node.remove();
	});
	await tick();
	await tick();
	function button(label: string) {
		const result = node.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
		if (!result) throw new Error(`Missing ${label}`);
		return result;
	}
	return { node, media, action, play, pause, button };
}

it("replaces native controls and synchronizes playback, seek, mute and end state", async () => {
	const { node, media, play, button } = await setup();
	expect(media.controls).toBe(false);
	expect(media.style.display).toBe("none");
	expect(play).not.toHaveBeenCalled();
	button("播放").click();
	await tick();
	expect(play).toHaveBeenCalledOnce();
	await vi.waitFor(() => expect(button("暂停").disabled).toBe(false));
	button("暂停").click();
	await tick();
	expect(button("播放")).toBeDefined();
	const seek = node.querySelector<HTMLInputElement>('input[aria-label="播放进度"]')!;
	seek.value = "45";
	seek.dispatchEvent(new Event("input", { bubbles: true }));
	await tick();
	expect(media.currentTime).toBe(45);
	expect(seek.getAttribute("aria-valuetext")).toBe("0:45 / 2:00");
	button("静音").click();
	media.dispatchEvent(new Event("volumechange"));
	await tick();
	expect(media.muted).toBe(true);
	expect(button("取消静音")).toBeDefined();
	const volume = node.querySelector<HTMLInputElement>('input[aria-label="音量"]')!;
	volume.value = "0.4";
	volume.dispatchEvent(new Event("input", { bubbles: true }));
	expect(media.volume).toBe(0.4);
	expect(media.muted).toBe(false);
	media.currentTime = 120;
	media.dispatchEvent(new Event("ended"));
	await tick();
	expect(seek.value).toBe("120");
	expect(node.querySelector("figcaption")?.textContent).toBe("Caption");
});

it("reports rejected playback and resource failures, and permits retry", async () => {
	const { node, media, play, button } = await setup();
	play.mockRejectedValueOnce(new Error("Unsupported format"));
	button("播放").click();
	await tick();
	await tick();
	expect(node.querySelector('[role="alert"]')?.textContent).toContain("无法开始播放");
	expect(button("播放").disabled).toBe(false);
	button("播放").click();
	await tick();
	expect(node.querySelector('[role="alert"]')).toBeNull();
	media.dispatchEvent(new Event("error"));
	await tick();
	expect(node.querySelector('[role="alert"]')?.textContent).toContain("无法播放此媒体");
});

it("keeps video visible and disables seeking before duration is known", async () => {
	const { node, media } = await setup("video");
	expect(media.style.display).toBe("");
	Object.defineProperty(media, "duration", { value: NaN });
	media.dispatchEvent(new Event("durationchange"));
	await tick();
	expect(node.querySelector<HTMLInputElement>('input[aria-label="播放进度"]')?.disabled).toBe(true);
});

it("stops detached media, restores native controls, and ignores stale enhancement requests", async () => {
	const { node, media, action, pause } = await setup();
	action.update("replacement");
	node.innerHTML = "<p>Another article</p>";
	action.update("newest");
	action.destroy();
	await tick();
	expect(pause).toHaveBeenCalledOnce();
	expect(media.controls).toBe(true);
	expect(media.style.display).toBe("");
	expect(node.querySelector("button")).toBeNull();
});

it("stops a pending play operation that resolves after leaving the reader", async () => {
	const { action, play, pause, button } = await setup();
	let finish!: () => void;
	play.mockImplementation(
		() =>
			new Promise<void>((resolve) => {
				finish = resolve;
			}),
	);
	button("播放").click();
	action.destroy();
	await tick();
	finish();
	await tick();
	expect(pause).toHaveBeenCalledTimes(2);
});

it("does not duplicate controls on content updates and enhances the replacement", async () => {
	const { node, media, action, pause } = await setup();
	const replacement =
		'<figure class="content-embed-media"><video controls src="https://example.com/clip.mp4"></video></figure>';
	node.innerHTML = replacement;
	action.update(replacement);
	await tick();
	await tick();
	action.update(replacement);
	await tick();
	expect(pause).toHaveBeenCalledOnce();
	expect(media.controls).toBe(true);
	expect(node.querySelectorAll('[role="group"]')).toHaveLength(1);
	expect(node.querySelector("video")?.controls).toBe(false);
});

it("requests fullscreen on the video frame so playback controls stay accessible", async () => {
	Object.defineProperty(document, "fullscreenEnabled", { configurable: true, value: true });
	cleanups.push(() => {
		Reflect.deleteProperty(document, "fullscreenEnabled");
	});
	const { node, button } = await setup("video");
	const frame = node.querySelector("figure")!;
	const request = vi.fn().mockResolvedValue(undefined);
	Object.defineProperty(frame, "requestFullscreen", { configurable: true, value: request });
	button("全屏").click();
	await tick();
	expect(request).toHaveBeenCalledOnce();
});

it("allows cancelling a slow play request without showing its late rejection", async () => {
	const { node, play, pause, button } = await setup();
	let reject!: (error: Error) => void;
	play.mockImplementation(
		() =>
			new Promise<void>((_resolve, fail) => {
				reject = fail;
			}),
	);
	button("播放").click();
	await tick();
	button("暂停").click();
	await tick();
	expect(pause).toHaveBeenCalledOnce();
	expect(button("播放").disabled).toBe(false);
	reject(new Error("Playback aborted"));
	await tick();
	expect(node.querySelector('[role="alert"]')).toBeNull();
});

function gallery(cells: string[]) {
	const node = document.createElement("article");
	node.innerHTML = `<div class="image-gallery" data-layout="${cells.length === 1 ? "single" : "stack"}" data-count="${cells.length}">${cells.map((cell, index) => `<div class="image-gallery-cell" data-depth="${index}">${cell}</div>`).join("")}</div>`;
	document.body.append(node);
	const action = mediaPlayers(node, node.innerHTML);
	cleanups.push(() => {
		action.destroy();
		node.remove();
	});
	return node;
}

const figure = (name: string) =>
	`<figure class="markdown-figure"><img src="https://example.com/${name}.png" alt="${name}" /><figcaption>${name}</figcaption></figure>`;

it("turns stacked images and opens the lightbox on double-click", async () => {
	vi.useFakeTimers();
	HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
		this.open = true;
	};
	const node = gallery([figure("a"), figure("b"), figure("c")]);
	await tick();
	await tick();
	const cells = [...node.querySelectorAll<HTMLElement>(".image-gallery-cell")];
	expect(node.querySelector(".image-gallery-controls span")?.textContent).toBe("1 / 3");
	cells[0]!
		.querySelector<HTMLButtonElement>(".image-gallery-open")!
		.dispatchEvent(new MouseEvent("click", { detail: 1 }));
	vi.advanceTimersByTime(250);
	await tick();
	expect(cells.map((cell) => cell.dataset.depth)).toEqual(["2", "0", "1"]);
	expect(cells[0]!.inert).toBe(true);
	cells[1]!
		.querySelector<HTMLButtonElement>(".image-gallery-open")!
		.dispatchEvent(new MouseEvent("click", { detail: 2 }));
	await tick();
	expect(node.querySelector<HTMLDialogElement>("dialog")?.open).toBe(true);
	expect(node.querySelector<HTMLImageElement>("dialog img")?.alt).toBe("b");
	vi.useRealTimers();
});

it("keeps blurred images out of the lightbox until revealed", async () => {
	const node = gallery([
		`<label class="image-gallery-reveal"><input type="checkbox" /><span>Show image</span><span>Hide image</span></label>${figure("secret")}`,
	]);
	await tick();
	await tick();
	const open = node.querySelector<HTMLButtonElement>(".image-gallery-open")!;
	open.click();
	await tick();
	expect(node.querySelector("dialog img")).toBeNull();
	const input = node.querySelector<HTMLInputElement>("input")!;
	input.checked = true;
	input.dispatchEvent(new Event("change", { bubbles: true }));
	open.click();
	await tick();
	expect(node.querySelector<HTMLImageElement>("dialog img")?.alt).toBe("secret");
});

it("collapses overflowing post text behind a toggle", async () => {
	const node = document.createElement("article");
	node.innerHTML = `<div class="post-text"><p class="post-text-content">Long</p></div>`;
	document.body.append(node);
	const content = node.querySelector<HTMLElement>(".post-text-content")!;
	Object.defineProperty(content, "scrollHeight", { value: 400 });
	Object.defineProperty(content, "clientHeight", { value: 160 });
	const action = mediaPlayers(node, node.innerHTML);
	await tick();
	await tick();
	const toggle = node.querySelector<HTMLButtonElement>(".post-text-toggle")!;
	expect(toggle.textContent).toBe("Show more");
	toggle.click();
	expect(node.querySelector<HTMLElement>(".post-text")?.dataset.expanded).toBe("true");
	expect(toggle.textContent).toBe("Show less");
	action.destroy();
	expect(node.querySelector(".post-text-toggle")).toBeNull();
	node.remove();
});

it("renders Mermaid fences in place of their source", async () => {
	const node = document.createElement("article");
	node.innerHTML = `<pre><code class="language-mermaid">graph LR\nA-->B</code></pre>`;
	document.body.append(node);
	const action = mediaPlayers(node, node.innerHTML);
	await vi.waitFor(() => expect(node.querySelector(".mermaid-diagram svg")).not.toBeNull());
	const pre = node.querySelector("pre")!;
	expect(pre.hidden).toBe(true);
	action.destroy();
	expect(node.querySelector(".mermaid-diagram")).toBeNull();
	expect(pre.hidden).toBe(false);
	node.remove();
});

it("draws the annotation arrow from the note to the mark", async () => {
	const node = document.createElement("article");
	node.innerHTML = `<figure class="content-embed-annotation"><p>Keep <mark class="annotation-mark">this</mark>.</p><figcaption class="annotation-note"><svg viewBox="0 0 44 30"><path d=""/></svg><span>Note</span></figcaption></figure>`;
	document.body.append(node);
	vi.spyOn(node.querySelector("mark")!, "getClientRects").mockReturnValue([
		new DOMRect(40, 10, 20, 16),
	] as unknown as DOMRectList);
	const action = mediaPlayers(node, node.innerHTML);
	await tick();
	await tick();
	expect(node.querySelector("path")?.getAttribute("d")).toMatch(/^M.+ C.+ M.+ L.+ L.+$/u);
	expect(node.querySelector("svg")?.style.visibility).toBe("visible");
	action.destroy();
	node.remove();
});
