import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { failed } from "@/lib/__tests__/responses";
import type { CommandResponse } from "@/lib/contracts/command";
import type { ChannelView, PhotoItem } from "@/lib/contracts/content";
import { createMomentSession } from "../session.svelte";

const { invoke, mounts } = vi.hoisted(() => ({
	invoke: vi.fn(),
	mounts: new Array<() => () => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("svelte", async (importOriginal) => ({
	...(await importOriginal<typeof import("svelte")>()),
	onMount: (callback: () => () => void) => mounts.push(callback),
}));

const photo: PhotoItem = {
	id: "photo",
	entryId: "photo",
	imageKey: "img/photo.png",
	thumbnailKey: "img/thumb.jpg",
	thumbHash: null,
	title: "Original",
	width: 10,
	height: 10,
	tags: [],
	date: null,
	description: null,
	geo: null,
	place: null,
	camera: null,
	settings: [],
};
const page: CommandResponse<ChannelView> = {
	status: "ready",
	data: { channel: "moment", photos: [photo], total: 1 },
};
const upload = { title: "Saved", description: null, tags: [], date: null, geo: null };

beforeEach(() => {
	mounts.length = 0;
	invoke.mockReset();
});
afterEach(() => vi.useRealTimers());

it("reports failed and mismatched responses", async () => {
	const wrongChannel: CommandResponse<ChannelView> = {
		status: "ready",
		data: { channel: "memos", memos: [], nextCursor: null },
	};
	const session = createMomentSession({ active: true, mainElement: null });
	for (const { response, message } of [
		{ response: failed, message: "offline" },
		{ response: wrongChannel, message: "The moment command returned the wrong channel." },
	]) {
		invoke.mockResolvedValue(response);
		await session.refresh();
		expect(session.error).toBe(message);
		session.reset();
		expect(session.error).toBeNull();
		session.initialize(response, session.version);
		expect(session.error).toBe(message);
	}
	session.initialize(page, session.version - 1);
	expect(session.content).toBeNull();
});

it.each(["create", "update", "delete"])(
	"keeps the gallery after a failed %s",
	async (operation) => {
		const session = createMomentSession({ active: false, mainElement: null });
		session.initialize(page, session.version);
		invoke.mockResolvedValue(failed);
		if (operation === "create") await session.createPhoto(upload, new File(["x"], "photo.png"));
		else if (operation === "update")
			await session.updatePhoto(photo.id, { title: "Saved", description: "", tags: [] });
		else await session.deletePhoto(photo.id);
		expect(session.content?.photos).toEqual([photo]);
	},
);

it("rejects unusable uploads", async () => {
	const session = createMomentSession({ active: false, mainElement: null });
	const unreadable = new File(["x"], "photo.png");
	vi.spyOn(unreadable, "arrayBuffer").mockRejectedValue(new Error("gone"));
	expect(await session.createPhoto(upload, unreadable)).toEqual({
		status: "failed",
		message: "The photo could not be read.",
	});
	invoke.mockResolvedValue({ status: "ready", data: [] });
	const pending = session.createPhoto(upload, new File(["x"], "photo.png"));
	session.reset();
	expect(await pending).toMatchObject({
		message: "Moment configuration changed. Select the photo again before uploading.",
	});
});

it("recovers from failed tag reads", async () => {
	const { tags } = createMomentSession({ active: false, mainElement: null });
	invoke.mockResolvedValueOnce(failed);
	await tags.refresh();
	expect(tags.error).toBe("offline");
	invoke.mockRejectedValueOnce(new Error("bridge gone"));
	await tags.refresh();
	expect(tags.error).toBe("Could not load tags. Try again.");
	invoke.mockResolvedValueOnce({ status: "ready", data: ["park"] });
	await tags.refresh();
	expect(tags.tags).toEqual(["park"]);
	expect(tags.error).toBeNull();
	expect(tags.loading).toBe(false);
});

it("polls while active and near the top", async () => {
	vi.useFakeTimers();
	invoke.mockImplementation(async (name: string) =>
		name === "read_channel" ? page : { status: "ready", data: [] },
	);
	const reads = () => invoke.mock.calls.filter(([name]) => name === "read_channel");
	const context = { active: false, mainElement: document.createElement("main") };
	createMomentSession(context);
	const unmounts = mounts.map((mount) => mount());
	await vi.advanceTimersByTimeAsync(60_000);
	expect(reads()).toHaveLength(0);
	context.active = true;
	await vi.advanceTimersByTimeAsync(60_000);
	expect(reads()).toHaveLength(1);
	context.mainElement.scrollTop = 500;
	window.dispatchEvent(new Event("focus"));
	expect(reads()).toHaveLength(1);
	for (const unmount of unmounts) unmount();
	context.mainElement.scrollTop = 0;
	await vi.advanceTimersByTimeAsync(120_000);
	expect(reads()).toHaveLength(1);
});
