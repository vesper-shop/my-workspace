import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { emptyMoment, failed } from "@/lib/__tests__/responses";
import type { CommandResponse } from "@/lib/contracts/command";
import type { ChannelView, KnowledgeDocument, KnowledgeEntry } from "@/lib/contracts/content";
import { createKnowledgeSession } from "../session.svelte";

const { invoke, mounts } = vi.hoisted(() => ({
	invoke: vi.fn(),
	mounts: new Array<() => () => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("svelte", async (importOriginal) => ({
	...(await importOriginal<typeof import("svelte")>()),
	onMount: (callback: () => () => void) => mounts.push(callback),
}));

const article = (id: string): KnowledgeDocument => ({
	id,
	title: id,
	summary: "",
	tags: [],
	visibility: "private",
	contentHash: id,
	createdAt: "2026-09-07T00:00:00Z",
	updatedAt: "2026-09-07T00:00:00Z",
	source: "Body",
	html: "<p>Body</p>",
	toc: [],
	stats: { wordCount: 1, readingMinutes: 1 },
});
const page = (ids: string[], nextCursor: string | null = null): CommandResponse<ChannelView> => ({
	status: "ready",
	data: { channel: "knowledge", knowledge: ids.map(article), nextCursor },
});
const draft = { title: "b", summary: "", body: "Body", tags: [] };
const update = { ...draft, expectedHash: "a", expectedUpdatedAt: "2026-09-07T00:00:00Z" };

beforeEach(() => {
	mounts.length = 0;
	invoke.mockReset();
});
afterEach(() => vi.useRealTimers());

const ids = ({ content }: { content: { knowledge: KnowledgeEntry[] } | null }) =>
	content === null ? [] : content.knowledge.map(({ id }) => id);

it("fills a short viewport", async () => {
	invoke.mockImplementation(async (_: string, { query }: { query: { cursor: string | null } }) =>
		query.cursor === null ? page(["a"], "next") : page(["b"]),
	);
	const session = createKnowledgeSession({
		active: true,
		mainElement: document.createElement("main"),
	});
	await session.enter();
	await vi.waitFor(() => expect(ids(session)).toEqual(["a", "b"]));
	session.loadMore();
	expect(invoke).toHaveBeenCalledTimes(2);
	expect(session.loadingMore).toBe(false);
});

it("reports failed and mismatched responses", async () => {
	const session = createKnowledgeSession({ active: true, mainElement: null });
	for (const { response, message } of [
		{ response: failed, message: "offline" },
		{ response: emptyMoment, message: "The knowledge command returned the wrong channel." },
	]) {
		invoke.mockResolvedValue(response);
		await session.refresh();
		expect(session.error).toBe(message);
		session.reset();
		expect(session.error).toBeNull();
		session.initialize(response, session.version);
		expect(session.error).toBe(message);
	}
});

it("reports unreadable articles", async () => {
	const session = createKnowledgeSession({ active: true, mainElement: null });
	invoke.mockResolvedValueOnce({ status: "ready", data: article("a") });
	expect(await session.readArticle("a", null)).toEqual({ status: "ready", data: article("a") });
	invoke.mockRejectedValueOnce(new Error("bridge gone"));
	expect(await session.readArticle("a", null)).toMatchObject({
		message: "Could not load the article. Please try again.",
	});
	invoke.mockResolvedValueOnce({ status: "ready", data: article("a") });
	const pending = session.readArticle("a", null);
	session.reset();
	expect(await pending).toMatchObject({
		message: "Knowledge configuration changed. Open the article again.",
	});
});

it("keeps the overview on failed writes", async () => {
	const session = createKnowledgeSession({ active: true, mainElement: null });
	session.initialize(page(["a"]), session.version);
	invoke.mockResolvedValue(failed);
	expect(await session.createKnowledge(draft)).toEqual(failed);
	expect(await session.updateKnowledge("a", update)).toEqual(failed);
	expect(ids(session)).toEqual(["a"]);
	invoke.mockResolvedValue({ status: "ready", data: article("b") });
	await session.createKnowledge(draft);
	expect(ids(session)).toEqual(["b", "a"]);
	const pending = session.createKnowledge(draft);
	session.reset();
	await pending;
	expect(session.content).toBeNull();
});

it("polls while active and near the top", async () => {
	vi.useFakeTimers();
	invoke.mockResolvedValue(page(["a"]));
	const context = { active: false, mainElement: document.createElement("main") };
	createKnowledgeSession(context);
	const unmounts = mounts.map((mount) => mount());
	await vi.advanceTimersByTimeAsync(60_000);
	expect(invoke).not.toHaveBeenCalled();
	context.active = true;
	await vi.advanceTimersByTimeAsync(60_000);
	expect(invoke).toHaveBeenCalledTimes(1);
	context.mainElement.scrollTop = 500;
	window.dispatchEvent(new Event("focus"));
	expect(invoke).toHaveBeenCalledTimes(1);
	context.mainElement.scrollTop = 0;
	for (const unmount of unmounts) unmount();
	await vi.advanceTimersByTimeAsync(120_000);
	expect(invoke).toHaveBeenCalledTimes(1);
});
