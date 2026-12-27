import { expect, it, vi } from "vite-plus/test";
import { mount, tick, unmount } from "svelte";
import type { PhotoItem } from "@/lib/contracts/content";
import MomentView from "../MomentView.svelte";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => path }));

function findElement<T extends Element>(target: ParentNode, selector: string): T {
	const element = target.querySelector<T>(selector);
	if (!element) throw new Error(`Missing element: ${selector}`);
	return element;
}

it("shows the recorded details and restores the share icon after copying a photo link", async () => {
	const clipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
	const writeText = vi.fn().mockResolvedValue(undefined);
	Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
	const photo: PhotoItem = {
		id: "harbour",
		entryId: "harbour",
		imageKey: "photos/harbour.jpg",
		thumbnailKey: "photos/harbour-thumb.jpg",
		thumbHash: null,
		title: "Harbour",
		width: 1200,
		height: 800,
		tags: [],
		date: "2026-10-01",
		description: null,
		geo: null,
		place: null,
		camera: "Apple iPhone 17",
		settings: ["26mm", "f/1.6"],
	};
	const target = document.createElement("div");
	document.body.append(target);
	const view = mount(MomentView, {
		target,
		props: {
			photos: [photo],
			tags: [],
			total: 1,
			onupload: vi.fn(),
			onupdate: vi.fn(),
			ondelete: vi.fn(),
		},
	});
	await tick();
	findElement<HTMLButtonElement>(target, '[aria-label="Open Harbour"]').click();
	await tick();
	const details = findElement(document.body, ".viewer aside");
	expect(details.textContent).toContain("Apple iPhone 17");
	expect(details.textContent).toContain("26mm · f/1.6");
	expect(details.textContent).not.toContain("Place");
	vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
	const share = findElement<HTMLButtonElement>(document.body, '[aria-label="Share photo"]');
	share.click();
	await vi.advanceTimersByTimeAsync(0);
	expect(writeText).toHaveBeenCalledWith("https://moment.kawa.ee/photos/harbour");
	expect(share.title).toBe("Link copied");
	await vi.advanceTimersByTimeAsync(2000);
	expect(share.title).toBe("Share photo");
	vi.useRealTimers();
	await unmount(view);
	target.remove();
	if (clipboard) Object.defineProperty(navigator, "clipboard", clipboard);
	else Reflect.deleteProperty(navigator, "clipboard");
	vi.restoreAllMocks();
});
