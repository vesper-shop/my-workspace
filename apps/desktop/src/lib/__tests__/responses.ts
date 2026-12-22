import type { CommandResponse } from "@/lib/contracts/command";
import type { ChannelView } from "@/lib/contracts/content";

export const failed: CommandResponse<never> = { status: "failed", message: "offline" };
export const emptyMoment: CommandResponse<ChannelView> = {
	status: "ready",
	data: { channel: "moment", photos: [], total: 0 },
};
