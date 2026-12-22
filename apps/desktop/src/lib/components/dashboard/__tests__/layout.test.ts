import { beforeEach, expect, it, vi } from "vite-plus/test";
import type { CommandResponse } from "@/lib/contracts/command";
import type { WidgetLayout } from "@/lib/contracts/dashboard";
import { createLayoutSession } from "../layout.svelte";

const { invoke, mounts } = vi.hoisted(() => ({
	invoke: vi.fn(),
	mounts: new Array<() => () => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("svelte", async (original) => ({
	...(await original<typeof import("svelte")>()),
	onMount: (callback: () => () => void) => mounts.push(callback),
}));
beforeEach(() => {
	invoke.mockReset();
	mounts.length = 0;
});
const original: WidgetLayout = {
	widgets: [{ id: "todo", widget: { kind: "planner", habits: [] } }],
	islandWidgetId: "todo",
};
const unpinned: WidgetLayout = { ...original, islandWidgetId: null };

it("does not replace a newer layout read with a delayed save response", async () => {
	const session = createLayoutSession();
	let finish!: (response: CommandResponse<null>) => void;
	invoke.mockReturnValueOnce(
		new Promise<CommandResponse<null>>((resolve) => {
			finish = resolve;
		}),
	);
	const save = session.save(original);
	invoke.mockResolvedValueOnce({ status: "ready", data: unpinned });
	await session.load();
	finish({ status: "ready", data: null });
	expect(await save).toBe(true);
	expect(session.layout?.islandWidgetId).toBeNull();
	expect(session.saving).toBe(false);
});

it("ignores startup responses and subsequent reads after disposal", async () => {
	let finish!: (response: CommandResponse<WidgetLayout>) => void;
	const pending = new Promise<CommandResponse<WidgetLayout>>((resolve) => {
		finish = resolve;
	});
	invoke.mockImplementation((command) => {
		if (command === "read_layout") return pending;
		if (command === "island_available") return Promise.resolve(true);
		return Promise.resolve({ status: "ready", data: [] });
	});
	const session = createLayoutSession();
	mounts[0]!()();
	finish({ status: "ready", data: original });
	await pending;
	await session.load();
	expect(session.layout).toBeNull();
	expect(session.islandAvailable).toBe(false);
	expect(invoke.mock.calls.filter(([command]) => command === "read_layout")).toHaveLength(1);
});

it("loads on mount", async () => {
	invoke.mockImplementation(async (command: string) => {
		if (command === "read_layout") return { status: "ready", data: original };
		if (command === "read_service_catalog")
			return { status: "ready", data: [{ id: "github", name: "GitHub" }] };
		return true;
	});
	const session = createLayoutSession();
	for (const mount of mounts) mount();
	await vi.waitFor(() => expect(session.serviceCatalog).toHaveLength(1));
	expect(session.layout).toEqual(original);
	expect(session.loading).toBe(false);
	expect(session.islandAvailable).toBe(true);
	expect(session.islandVisible).toBe(true);
	expect(session.serviceCatalogError).toBeNull();
});

it("reports failures", async () => {
	invoke.mockImplementation(async (command: string) =>
		command.endsWith("island_available") || command === "read_island_visible"
			? false
			: { status: "failed", message: `${command} failed` },
	);
	const session = createLayoutSession();
	for (const mount of mounts) mount();
	await vi.waitFor(() => expect(session.serviceCatalogError).toBe("read_service_catalog failed"));
	expect(session.error).toBe("read_layout failed");
	expect(await session.save(original)).toBe(false);
	expect(session.error).toBe("save_layout failed");
	await session.reset();
	expect(session.error).toBe("reset_layout failed");
	await session.setIslandVisible(true);
	expect(session.error).toBe("set_island_visible failed");
	expect(session.islandVisible).toBe(false);
	expect(session.layout).toBeNull();
});

it("resets the layout", async () => {
	const session = createLayoutSession();
	invoke.mockResolvedValueOnce({ status: "ready", data: unpinned });
	const reset = session.reset();
	expect(await session.save(original)).toBe(false);
	await session.reset();
	await reset;
	expect(session.layout).toEqual(unpinned);
	expect(invoke).toHaveBeenCalledTimes(1);
	invoke.mockResolvedValueOnce({ status: "ready", data: null });
	await session.setIslandVisible(true);
	expect(session.islandVisible).toBe(true);
});
