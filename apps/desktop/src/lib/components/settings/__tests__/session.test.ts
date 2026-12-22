import { expect, it, vi } from "vite-plus/test";
import type { CommandResponse } from "@/lib/contracts/command";
import type { ConfigurationStatus } from "@/lib/contracts/settings";
import { createSettingsSession } from "../session.svelte";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

it.each<"ready" | "failed">(["ready", "failed"])(
	"ignores a stale %s configuration response",
	async (status) => {
		const current: ConfigurationStatus = {
			ugos: { status: "missing" },
			account: { status: "missing" },
			notionCalendar: { status: "missing" },
			codexResets: { enabled: false },
			appLock: { status: "missing" },
			appLockDev: false,
			spotify: { status: "missing" },
			qqMusic: { status: "ready", data: "Connected" },
			publication: { x: false, xAvailable: true },
			telegram: { status: "missing" },
			nowledge: { status: "missing" },
		};
		let finish: (response: CommandResponse<ConfigurationStatus>) => void = () => {
			throw new Error("Read not started");
		};
		const pending = new Promise<CommandResponse<ConfigurationStatus>>((resolve) => {
			finish = resolve;
		});
		invoke.mockReset();
		invoke.mockReturnValueOnce(pending).mockResolvedValueOnce({ status: "ready", data: current });
		const session = createSettingsSession({
			resetContent: vi.fn(),
			initializeConsumers: vi.fn(),
			refreshDashboard: vi.fn(),
		});
		const older = session.loadConfiguration();
		await session.loadConfiguration();
		finish(
			status === "ready"
				? { status: "ready", data: { ...current, qqMusic: { status: "missing" } } }
				: { status: "failed", message: "Old read failed" },
		);
		await older;
		expect(session.configuration).toEqual(current);
		expect(session.error).toBeNull();
	},
);

it.each([true, false])(
	"saves Codex Resets enabled=%s through Rust and reloads settings",
	async (enabled) => {
		invoke.mockReset();
		invoke.mockResolvedValueOnce({ status: "ready", data: "codex-resets" });
		invoke.mockResolvedValueOnce({ status: "failed", message: "Read unavailable" });
		const session = createSettingsSession({
			resetContent: vi.fn(),
			initializeConsumers: vi.fn(),
			refreshDashboard: vi.fn(),
		});
		expect(await session.saveCodexResets({ enabled })).toEqual({
			status: "ready",
			data: "codex-resets",
		});
		expect(invoke).toHaveBeenNthCalledWith(1, "save_codex_resets", { configuration: { enabled } });
		expect(invoke).toHaveBeenNthCalledWith(2, "read_configuration");
		expect(session.error).toBe("Read unavailable");
	},
);

it("returns a Codex Resets save failure without reloading configuration", async () => {
	invoke.mockReset();
	invoke.mockResolvedValueOnce({ status: "failed", message: "Settings unavailable" });
	const session = createSettingsSession({
		resetContent: vi.fn(),
		initializeConsumers: vi.fn(),
		refreshDashboard: vi.fn(),
	});
	expect(await session.saveCodexResets({ enabled: true })).toEqual({
		status: "failed",
		message: "Settings unavailable",
	});
	expect(invoke).toHaveBeenCalledTimes(1);
});

it.each([
	{ operation: "ugos", command: "save_ugos_configuration" },
	{ operation: "account", command: "sign_in" },
	{ operation: "spotify", command: "connect_spotify" },
	{ operation: "calendar", command: "save_notion_calendar" },
	{ operation: "nowledge", command: "save_nowledge_configuration" },
	{ operation: "lock", command: "save_app_lock" },
	{ operation: "unlock", command: "remove_app_lock" },
])("reloads after $command", async ({ operation, command }) => {
	const effects = {
		resetContent: vi.fn(),
		initializeConsumers: vi.fn(async () => {}),
		refreshDashboard: vi.fn(async () => {}),
	};
	const session = createSettingsSession(effects);
	const save = () => {
		if (operation === "ugos")
			return session.saveUgosConfiguration({ username: "me", password: "secret" });
		if (operation === "account") return session.switchAccount("sign_in");
		if (operation === "spotify") return session.connectSpotify("client");
		if (operation === "calendar")
			return session.saveNotionCalendar({ viewUrl: "https://notion.example" });
		if (operation === "nowledge")
			return session.saveNowledge({ url: "https://nowledge.example", apiKey: "key" });
		if (operation === "lock") return session.saveAppLock("secret");
		return session.removeAppLock();
	};
	invoke.mockReset();
	invoke.mockResolvedValue({ status: "failed", message: "Settings unavailable" });
	expect(await save()).toEqual({ status: "failed", message: "Settings unavailable" });
	expect(invoke.mock.calls.map(([name]) => name)).toEqual([command]);
	invoke.mockResolvedValueOnce({ status: "ready", data: "saved" });
	expect(await save()).toEqual({ status: "ready", data: "saved" });
	expect(invoke).toHaveBeenLastCalledWith("read_configuration");
	expect(effects.refreshDashboard).toHaveBeenCalledTimes(operation === "ugos" ? 1 : 0);
	expect(effects.resetContent).toHaveBeenCalledTimes(operation === "account" ? 1 : 0);
	expect(effects.initializeConsumers).toHaveBeenCalledTimes(operation === "account" ? 1 : 0);
	expect(session.spotifyRevision).toBe(operation === "spotify" ? 1 : 0);
});
