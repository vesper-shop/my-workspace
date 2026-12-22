import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";
import { emptyMoment, failed } from "@/lib/__tests__/responses";
import type { CommandResponse } from "@/lib/contracts/command";
import type { ChannelView, MemoView } from "@/lib/contracts/content";
import { createMemosSession } from "../session.svelte";

const { invoke, mounts } = vi.hoisted(() => ({
	invoke: vi.fn(),
	mounts: new Array<() => () => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("svelte", async (importOriginal) => ({
	...(await importOriginal<typeof import("svelte")>()),
	onMount: (callback: () => () => void) => mounts.push(callback),
}));

type Query = { cursor: string | null; search: string | null; tags: string[] };

const memo = (id: string): MemoView => ({
	id,
	content: id,
	html: id,
	tags: [],
	createdAt: "2026-09-10",
	visibility: "private",
	pinned: false,
	favorite: false,
	archived: false,
});
const page = (ids: string[], nextCursor: string | null = null): CommandResponse<ChannelView> => ({
	status: "ready",
	data: { channel: "memos", memos: ids.map(memo), nextCursor },
});

let read: (query: Query) => CommandResponse<ChannelView> = () => page([]);
let command: (name: string) => object = () => ({ status: "ready", data: [] });
const reads = () => invoke.mock.calls.filter(([name]) => name === "read_channel");

beforeEach(() => {
	mounts.length = 0;
	read = () => page([]);
	command = () => ({ status: "ready", data: [] });
	invoke.mockReset();
	invoke.mockImplementation(async (name: string, args: { query: Query }) =>
		name === "read_channel" ? read(args.query) : command(name),
	);
});
afterEach(() => vi.useRealTimers());

const ids = ({ content }: { content: { memos: MemoView[] } | null }) =>
	content === null ? [] : content.memos.map(({ id }) => id);

describe("reading the feed", () => {
	it("fills a short viewport", async () => {
		read = ({ cursor }) => (cursor === null ? page(["a"], "next") : page(["b"]));
		const session = createMemosSession({
			active: true,
			mainElement: document.createElement("main"),
		});
		await session.enter();
		await vi.waitFor(() => expect(ids(session)).toEqual(["a", "b"]));
		session.loadMore();
		expect(reads()).toHaveLength(2);
		expect(session.loadingMore).toBe(false);
	});

	it("keeps later pages on refresh", async () => {
		const first = Array.from({ length: 25 }, (_, index) => `m${index}`);
		const session = createMemosSession({ active: false, mainElement: null });
		session.initialize(page([...first, "tail"], "older"), session.version);
		read = () => page(["new", ...first.slice(0, 24)], "fresh");
		await session.refresh();
		expect(ids(session)).toEqual(["new", ...first.slice(0, 24), "tail"]);
		expect(session.content?.nextCursor).toBe("older");
	});

	it("reports failed and mismatched responses", async () => {
		const session = createMemosSession({ active: true, mainElement: null });
		for (const { response, message } of [
			{ response: failed, message: "offline" },
			{ response: emptyMoment, message: "The memos command returned the wrong channel." },
		]) {
			read = () => response;
			await session.refresh();
			expect(session.error).toBe(message);
			session.reset();
			expect(session.error).toBeNull();
			session.initialize(response, session.version);
			expect(session.error).toBe(message);
		}
		session.initialize(page(["late"]), session.version - 1);
		expect(session.content).toBeNull();
	});
});

describe("filtering", () => {
	it("pages within a filter", async () => {
		const session = createMemosSession({
			active: true,
			mainElement: document.createElement("main"),
		});
		read = ({ cursor }) => (cursor === null ? page(["a"], "next") : page(["b"]));
		expect(await session.filterMemos("walk", ["park"], "favorites")).toBeNull();
		await vi.waitFor(() => expect(ids(session)).toEqual(["a", "b"]));
		expect(session.filters).toEqual({ search: "walk", tags: ["park"] });
		expect(reads()[1]?.[1].query).toMatchObject({
			cursor: "next",
			search: "walk",
			tags: ["park"],
			favoritesOnly: true,
		});
	});

	it("returns filter failures", async () => {
		const session = createMemosSession({ active: true, mainElement: null });
		read = () => failed;
		expect(await session.filterMemos("walk", [], "active")).toBe("offline");
		read = () => emptyMoment;
		expect(await session.filterMemos("", [], "archived")).toBe(
			"The memo command returned the wrong channel.",
		);
	});

	it("rereads after a display change", async () => {
		const session = createMemosSession({ active: true, mainElement: null });
		session.initialize(page(["a"], "old"), session.version);
		const { version } = session;
		session.memoDisplay = "active";
		expect(session.version).toBe(version);
		session.memoDisplay = "archived";
		expect(session.memoDisplay).toBe("archived");
		session.loadMore();
		expect(reads()).toHaveLength(0);
		read = () => page(["archived"]);
		await session.enter();
		expect(ids(session)).toEqual(["archived"]);
	});
});

describe("revealing a memo", () => {
	it("pages until found", async () => {
		const session = createMemosSession({ active: true, mainElement: null });
		expect(await session.revealMemo("c")).toBe(false);
		session.initialize(page(["a"], "1"), session.version);
		read = ({ cursor }) => (cursor === "1" ? page(["b"], "2") : page(["c"]));
		expect(await session.revealMemo("a")).toBe(true);
		expect(await session.revealMemo("c")).toBe(true);
		expect(ids(session)).toEqual(["a", "b", "c"]);
		expect(await session.revealMemo("missing")).toBe(false);
	});

	it("stops on a failed page", async () => {
		const session = createMemosSession({ active: true, mainElement: null });
		session.initialize(page(["a"], "1"), session.version);
		read = () => failed;
		expect(await session.revealMemo("b")).toBe(false);
		expect(reads()).toHaveLength(1);
	});
});

describe("writing", () => {
	it.each(["create", "import", "update", "delete"])("ignores a stale %s", async (operation) => {
		const session = createMemosSession({ active: false, mainElement: null });
		session.initialize(page(["a"]), session.version);
		const write = () => {
			if (operation === "create") return session.createMemo("x", "public");
			if (operation === "import") return session.importXMemo("https://x.com/1", "public");
			if (operation === "update")
				return session.updateMemo("a", { content: "x", visibility: "public" });
			return session.deleteMemo("a");
		};
		command = () => failed;
		expect(await write()).toEqual(failed);
		expect(ids(session)).toEqual(["a"]);
		command = (name) => ({ status: "ready", data: name === "read_memo_tags" ? [] : memo("b") });
		const pending = write();
		session.reset();
		await pending;
		expect(session.content).toBeNull();
	});

	it("tracks publications", async () => {
		const session = createMemosSession({ active: false, mainElement: null });
		command = () => failed;
		expect(await session.publish(memo("a"), "x")).toEqual(failed);
		await session.readPublications();
		expect(session.publicationError).toBe("offline");
		expect([...session.publications]).toEqual([]);
		command = () => ({ status: "ready", data: [{ memoId: "b", provider: "telegram" }] });
		await session.publish(memo("a"), "x");
		await session.readPublications();
		expect(session.publicationError).toBeNull();
		expect([...session.publications]).toEqual(["x:a", "telegram:b"]);
	});
});

describe("tags", () => {
	it("recovers from failed reads", async () => {
		const { tags } = createMemosSession({ active: false, mainElement: null });
		command = () => failed;
		await tags.refresh();
		expect(tags.error).toBe("offline");
		command = () => {
			throw new Error("bridge gone");
		};
		await tags.refresh();
		expect(tags.error).toBe("Could not load tags. Try again.");
		command = () => ({ status: "ready", data: [{ name: "park", count: 1 }] });
		await tags.refresh();
		expect(tags.error).toBeNull();
		expect(tags.tags).toEqual([{ name: "park", count: 1 }]);
		expect(tags.loading).toBe(false);
	});
});

it("polls while active and near the top", async () => {
	vi.useFakeTimers();
	const context = { active: false, mainElement: document.createElement("main") };
	createMemosSession(context);
	const unmounts = mounts.map((mount) => mount());
	await vi.advanceTimersByTimeAsync(60_000);
	expect(reads()).toHaveLength(0);
	context.active = true;
	await vi.advanceTimersByTimeAsync(60_000);
	expect(reads()).toHaveLength(1);
	context.mainElement.scrollTop = 500;
	window.dispatchEvent(new Event("focus"));
	expect(reads()).toHaveLength(1);
	const tagReads = () => invoke.mock.calls.filter(([name]) => name === "read_memo_tags").length;
	const before = tagReads();
	await vi.advanceTimersByTimeAsync(600_000);
	expect(tagReads()).toBeGreaterThan(before);
	for (const unmount of unmounts) unmount();
	const { length } = invoke.mock.calls;
	await vi.advanceTimersByTimeAsync(120_000);
	window.dispatchEvent(new Event("focus"));
	expect(invoke.mock.calls).toHaveLength(length);
});
