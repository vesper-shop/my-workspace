<script lang="ts">
	import { ChevronLeft, ChevronRight, X } from "@lucide/svelte";

	let { gallery }: { gallery: HTMLElement } = $props();

	const cells = $derived([...gallery.querySelectorAll<HTMLElement>(":scope > .image-gallery-cell")]);
	const count = $derived(cells.length);
	const stack = $derived(gallery.dataset.layout === "stack");
	let front = $state(0);
	let active = $state<number | null>(null);
	let reveals = $state(0);
	let dialog = $state<HTMLDialogElement | null>(null);
	let swipe: number | null = null;
	let pendingTurn: ReturnType<typeof setTimeout> | undefined;

	const concealed = (index: number) => {
		void reveals;
		return cells[index]?.querySelector<HTMLInputElement>(".image-gallery-reveal input")?.checked === false;
	};
	const viewable = $derived(cells.flatMap((_, index) => (concealed(index) ? [] : [index])));
	const position = $derived(active === null ? 0 : viewable.indexOf(active));
	const shown = $derived.by(() => {
		if (active === null) return null;
		const image = cells[active]?.querySelector("img");
		if (!image) return null;
		const caption = cells[active]?.querySelector("figcaption")?.textContent ?? "";
		return { src: image.currentSrc || image.src, alt: image.alt, caption };
	});

	function turn(offset: number) {
		front = (front + offset + count) % count;
	}

	function step(offset: number) {
		const next = viewable[(position + offset + viewable.length) % viewable.length];
		if (next !== undefined) active = next;
	}

	function open(index: number) {
		if (concealed(index)) return;
		active = index;
		dialog?.showModal();
	}

	function press(index: number, event: MouseEvent) {
		if (!stack) {
			open(index);
			return;
		}
		clearTimeout(pendingTurn);
		pendingTurn = undefined;
		if (event.detail <= 1) pendingTurn = setTimeout(() => turn(1), 250);
		else open(front);
	}

	$effect(() => {
		const buttons = cells.map((cell, index) => {
			const button = document.createElement("button");
			button.type = "button";
			button.className = "image-gallery-open";
			button.setAttribute("aria-label", stack ? "Next image, double-click to open" : "Open image");
			button.addEventListener("click", (event) => press(index, event));
			cell.append(button);
			return button;
		});
		const changed = () => reveals++;
		gallery.addEventListener("change", changed);
		return () => {
			clearTimeout(pendingTurn);
			gallery.removeEventListener("change", changed);
			for (const button of buttons) button.remove();
		};
	});

	$effect(() => {
		if (!stack) return;
		cells.forEach((cell, index) => {
			const depth = (index - front + count) % count;
			cell.dataset.depth = String(Math.min(depth, 3));
			cell.inert = depth !== 0;
		});
	});

	function closed() {
		if (active !== null && stack) front = active;
		active = null;
	}
</script>

{#if stack}
	<div class="image-gallery-controls">
		<button type="button" aria-label="Previous image" title="Previous image" onclick={() => turn(-1)}><ChevronLeft size={14} /></button>
		<span aria-live="polite">{front + 1} / {count}</span>
		<button type="button" aria-label="Next image" title="Next image" onclick={() => turn(1)}><ChevronRight size={14} /></button>
	</div>
{/if}
<dialog
	bind:this={dialog}
	class="image-lightbox"
	aria-label="Image viewer"
	onclose={closed}
	onkeydown={(event) => {
		if (event.key === "ArrowLeft") step(-1);
		if (event.key === "ArrowRight") step(1);
	}}
	onpointerdown={(event) => {
		swipe = event.pointerType === "mouse" ? null : event.clientX;
	}}
	onpointerup={(event) => {
		if (swipe === null) return;
		const distance = event.clientX - swipe;
		swipe = null;
		if (Math.abs(distance) > 48 && viewable.length > 1) step(distance < 0 ? 1 : -1);
	}}
>
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="stage" onclick={(event) => { if (event.target === event.currentTarget) dialog?.close(); }}>
		{#if shown}
			<figure>
				<img src={shown.src} alt={shown.alt} referrerpolicy="no-referrer" draggable="false" />
				{#if shown.caption}<figcaption>{shown.caption}</figcaption>{/if}
			</figure>
		{/if}
	</div>
	{#if viewable.length > 1}
		<span class="counter" aria-live="polite">{position + 1} / {viewable.length}</span>
		<button type="button" class="step previous" aria-label="Previous image" title="Previous image" onclick={() => step(-1)}><ChevronLeft size={20} /></button>
		<button type="button" class="step next" aria-label="Next image" title="Next image" onclick={() => step(1)}><ChevronRight size={20} /></button>
	{/if}
	<button type="button" class="close" aria-label="Close image" title="Close image" onclick={() => dialog?.close()}><X size={18} /></button>
</dialog>

<style>
	.image-lightbox { width: 100vw; max-width: none; height: 100vh; max-height: none; margin: 0; padding: 0; border: 0; background: transparent; color: var(--color-on-dark); outline: none; touch-action: pan-y pinch-zoom; }
	.image-lightbox::backdrop { background: color-mix(in srgb, var(--color-overlay) 90%, black); }
	.stage { display: grid; width: 100%; height: 100%; padding: 3.5rem 4.5rem; place-items: center; }
	.image-lightbox figure { display: grid; min-height: 0; margin: 0; justify-items: center; }
	.image-lightbox img { display: block; max-width: min(100%, 80rem); max-height: calc(100vh - 9rem); margin: 0; border: 0; border-radius: var(--radius-md); object-fit: contain; user-select: none; }
	.image-lightbox figcaption { max-width: 40rem; margin-top: 0.75rem; color: color-mix(in srgb, var(--color-on-dark) 75%, transparent); font-size: 0.8125rem; text-align: center; }
	.counter { position: absolute; top: 1.25rem; left: 50%; padding: 0.25rem 0.75rem; border-radius: var(--radius-full); background: color-mix(in srgb, var(--color-on-dark) 10%, transparent); font-size: 0.8125rem; font-variant-numeric: tabular-nums; translate: -50% 0; }
	.image-lightbox button { position: absolute; display: flex; width: 2.5rem; height: 2.5rem; align-items: center; justify-content: center; border: 0; border-radius: var(--radius-full); background: color-mix(in srgb, var(--color-on-dark) 10%, transparent); color: inherit; cursor: pointer; }
	.image-lightbox button:hover { background: color-mix(in srgb, var(--color-on-dark) 22%, transparent); }
	.image-lightbox button:focus-visible { outline: 2px solid var(--color-on-dark); outline-offset: 2px; }
	.close { top: 0.75rem; right: 0.75rem; }
	.step { top: 50%; translate: 0 -50%; }
	.previous { left: 1rem; }
	.next { right: 1rem; }
	@media (max-width: 720px) {
		.stage { padding: 3.5rem 0.5rem 4.5rem; }
		.step { top: auto; bottom: 1rem; translate: none; }
		.previous { left: calc(50% - 3.5rem); }
		.next { right: calc(50% - 3.5rem); }
	}
</style>
