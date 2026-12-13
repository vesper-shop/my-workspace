import { mount, tick, unmount } from "svelte";
import ImageGallery from "./ImageGallery.svelte";
import MediaControls from "./MediaControls.svelte";

function drawAnnotationArrow(figure: HTMLElement) {
	const mark = figure.querySelector(".annotation-mark");
	const note = figure.querySelector<HTMLElement>(".annotation-note > a, .annotation-note > span");
	const caption = figure.querySelector<HTMLElement>(".annotation-note");
	const svg = caption?.querySelector("svg");
	const path = svg?.querySelector("path");
	const target = mark && [...mark.getClientRects()].at(-1);
	if (!target || !note || !caption || !svg || !path) return;
	const box = figure.getBoundingClientRect();
	const x = (target.left + target.right) / 2 - box.left;
	const y = target.bottom - box.top + 3;
	caption.style.paddingLeft = "0px";
	const minimumWidth = Math.min(note.getBoundingClientRect().width, 160);
	caption.style.paddingLeft = `${Math.max(24, Math.min(x + 24, box.width - minimumWidth))}px`;
	const label = note.getBoundingClientRect();
	const startX = label.left - box.left - 7;
	const startY = label.top - box.top + Number.parseFloat(getComputedStyle(note).lineHeight) / 2;
	svg.setAttribute("viewBox", `0 0 ${box.width} ${box.height}`);
	path.setAttribute(
		"d",
		`M${startX} ${startY} C${startX - 16} ${startY} ${x} ${y + 14} ${x} ${y} M${x - 3} ${y + 5} L${x} ${y} L${x + 3} ${y + 5}`,
	);
	svg.style.visibility = "visible";
}

// Enhance compiled HTML in both readers while preserving the compiler's no-JS fallback.
export function mediaPlayers(node: HTMLElement, html: string | null) {
	let content = html;
	let generation = 0;
	let dispose: (() => void)[] = [];

	function clear() {
		for (const cleanup of dispose) cleanup();
		dispose = [];
	}

	async function enhance() {
		const request = ++generation;
		clear();
		await tick();
		if (request !== generation) return;
		for (const media of [...node.querySelectorAll("audio"), ...node.querySelectorAll("video")]) {
			const frame = media.parentElement;
			if (frame === null || !frame.classList.contains("content-embed-media")) continue;
			const controls = media.controls;
			const display = media.style.display;
			const target = document.createElement("div");
			media.after(target);
			const component = mount(MediaControls, { target, props: { media, frame } });
			media.controls = false;
			if (media instanceof HTMLAudioElement) media.style.display = "none";
			dispose.push(() => {
				media.pause();
				void unmount(component);
				target.remove();
				media.controls = controls;
				media.style.display = display;
			});
		}
		for (const gallery of node.querySelectorAll<HTMLElement>(".image-gallery")) {
			const target = document.createElement("div");
			gallery.after(target);
			const component = mount(ImageGallery, { target, props: { gallery } });
			dispose.push(() => {
				void unmount(component);
				target.remove();
			});
		}
		for (const text of node.querySelectorAll<HTMLElement>(".post-text")) {
			const content = text.querySelector<HTMLElement>(".post-text-content");
			if (content === null || content.scrollHeight <= content.clientHeight) continue;
			const toggle = document.createElement("button");
			toggle.type = "button";
			toggle.className = "post-text-toggle";
			const render = (expanded: boolean) => {
				text.dataset.expanded = String(expanded);
				toggle.textContent = expanded ? "Show less" : "Show more";
				toggle.setAttribute("aria-expanded", String(expanded));
			};
			toggle.addEventListener("click", () => render(text.dataset.expanded !== "true"));
			text.dataset.overflowing = "true";
			render(false);
			text.append(toggle);
			dispose.push(() => {
				toggle.remove();
				delete text.dataset.expanded;
				delete text.dataset.overflowing;
			});
		}
		const annotations = [...node.querySelectorAll<HTMLElement>(".content-embed-annotation")];
		if (annotations.length > 0) {
			const draw = () => annotations.forEach(drawAnnotationArrow);
			const observer = new ResizeObserver(draw);
			for (const figure of annotations) observer.observe(figure);
			document.fonts.addEventListener("loadingdone", draw);
			draw();
			dispose.push(() => {
				observer.disconnect();
				document.fonts.removeEventListener("loadingdone", draw);
			});
		}
		const diagrams = [...node.querySelectorAll<HTMLElement>("pre > code.language-mermaid")].map(
			(code) => {
				const pre = code.parentElement!;
				const figure = document.createElement("figure");
				figure.className = "mermaid-diagram";
				figure.setAttribute("aria-label", "Mermaid diagram");
				pre.after(figure);
				dispose.push(() => {
					figure.remove();
					pre.hidden = false;
				});
				return { pre, figure, source: code.textContent ?? "" };
			},
		);
		if (diagrams.length > 0) {
			const renderDiagrams = async () => {
				const { renderMermaid } = await import("./mermaid");
				for (const { pre, figure, source } of diagrams) {
					void renderMermaid(source).then((svg) => {
						if (request !== generation) return;
						figure.innerHTML = svg;
						pre.hidden = true;
					});
				}
			};
			const theme = new MutationObserver(() => void renderDiagrams());
			theme.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
			dispose.push(() => theme.disconnect());
			void renderDiagrams();
		}
	}
	void enhance();
	return {
		update(next: string) {
			if (content === next) return;
			content = next;
			void enhance();
		},
		destroy() {
			generation++;
			clear();
		},
	};
}
