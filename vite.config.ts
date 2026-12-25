import { defineConfig } from "vite-plus";

export default defineConfig({
	fmt: {
		overrides: [{ files: ["**/*.{js,ts}"], options: { useTabs: true } }],
		ignorePatterns: ["**/*.svelte"],
	},
	test: {
		projects: ["apps/desktop/vite.config.ts"],
		coverage: {
			reportsDirectory: "coverage/frontend",
			include: ["apps/desktop/src/**/*.ts"],
			exclude: ["**/*.d.ts", "**/__tests__/**"],
			thresholds: { statements: 80, branches: 80, functions: 80, lines: 80 },
			reporter: ["text", "html", "json-summary"],
		},
	},
});
