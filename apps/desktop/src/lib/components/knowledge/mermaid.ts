import mermaid from "mermaid";

let renders = 0;

export async function renderMermaid(source: string) {
	const style = getComputedStyle(document.documentElement);
	const token = (name: string) => style.getPropertyValue(`--color-${name}`).trim();
	const [background, foreground, muted, mutedForeground, border, accent, warning, success] = [
		"background",
		"foreground",
		"muted",
		"muted-foreground",
		"border-strong",
		"accent",
		"warning",
		"success",
	].map(token);
	mermaid.initialize({
		startOnLoad: false,
		securityLevel: "strict",
		theme: "base",
		themeVariables: {
			darkMode: document.documentElement.classList.contains("dark"),
			fontFamily: style.getPropertyValue("--font-sans").trim(),
			fontSize: "14px",
			background,
			mainBkg: muted,
			primaryColor: muted,
			primaryTextColor: foreground,
			primaryBorderColor: border,
			secondaryColor: background,
			secondaryTextColor: foreground,
			secondaryBorderColor: border,
			tertiaryColor: background,
			tertiaryTextColor: foreground,
			tertiaryBorderColor: border,
			nodeBorder: border,
			nodeTextColor: foreground,
			textColor: foreground,
			titleColor: foreground,
			lineColor: mutedForeground,
			clusterBkg: background,
			clusterBorder: border,
			edgeLabelBackground: background,
			noteBkgColor: background,
			noteTextColor: foreground,
			noteBorderColor: warning,
			actorBkg: muted,
			actorBorder: border,
			actorTextColor: foreground,
			actorLineColor: mutedForeground,
			signalColor: mutedForeground,
			signalTextColor: foreground,
			labelBoxBkgColor: muted,
			labelBoxBorderColor: border,
			labelTextColor: foreground,
			loopTextColor: foreground,
			activationBkgColor: muted,
			activationBorderColor: accent,
			sequenceNumberColor: background,
			pie1: accent,
			pie2: success,
			pie3: warning,
			pie4: mutedForeground,
			pieOpacity: "1",
			pieStrokeColor: background,
			pieOuterStrokeColor: border,
			pieTitleTextColor: foreground,
			pieSectionTextColor: background,
			pieLegendTextColor: foreground,
			git0: accent,
			git1: success,
			git2: warning,
			git3: mutedForeground,
		},
	});
	const { svg } = await mermaid.render(`knowledge-mermaid-${++renders}`, source);
	return svg;
}
