// should not generate diagnostics
import type { Player } from "./issue12073Player.js";

class GameController {
	players: Record<number, Player>;

	updatePlayersByEntries() {
		for (const [i, player] of Object.entries(this.players)) {
			switch (player.state) {
				case "running":
				case "jumping":
				case "ducking":
					break;
			}
		}
	}

	updatePlayersByValues() {
		for (const player of Object.values(this.players)) {
			switch (player.state) {
				case "running":
				case "jumping":
				case "ducking":
					break;
			}
		}
	}
}
