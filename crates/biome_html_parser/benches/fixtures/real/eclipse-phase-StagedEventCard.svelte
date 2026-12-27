<script lang="ts">
import {
	disorders,
	formatStressResidual,
	type InitiativeBreakdown,
	parseDamageFormula,
	resolveStressApplication,
	resolveSuccessTest,
	STRESS_CATEGORY_LABELS,
	type StressCategory,
	type StressResidual,
	SURPRISED_INITIATIVE_MODIFIER,
	type TestModifierSource,
	withSurprised,
} from "@eclipse-phase-gm-platform/eclipse-phase";
import Dices from "@lucide/svelte/icons/dices";
import type { Id } from "$convex/_generated/dataModel.js";
import TestTargetBreakdown from "$lib/components/test-target-breakdown/TestTargetBreakdown.svelte";
import { Badge } from "$lib/components/ui/badge";
import { Button } from "$lib/components/ui/button";
import * as ButtonGroup from "$lib/components/ui/button-group";
import { Checkbox } from "$lib/components/ui/checkbox";
import { Combobox, type ComboboxOption } from "$lib/components/ui/combobox";
import { Input } from "$lib/components/ui/input";
import { Label } from "$lib/components/ui/label";
import { RollInput } from "$lib/components/ui/roll-input";
import * as Select from "$lib/components/ui/select";
import { Textarea } from "$lib/components/ui/textarea";
import { DiceRollButton, type DieType, diceRoller } from "$lib/dice";
import { stagedCommitFor } from "../session-page.eventKinds";
import {
	meshAttackPreview,
	opposedParticipantView,
	testTargetBreakdownForView,
} from "../session-page.helpers";
import type {
	DamageDieEntry,
	OpposedResolutionState,
	OpposedSide,
	RollParticipant,
	StagedEventView,
	SuccessTestView,
} from "../session-page.types";
import AreaStagedCard from "./AreaStagedCard.svelte";
import AttackStagedCard from "./AttackStagedCard.svelte";
import CompactSpatialEventRow from "./CompactSpatialEventRow.svelte";
import { compactSpatialEntry } from "./compact-spatial-event";
import DamageDiceRoller from "./DamageDiceRoller.svelte";
import DeleteEventButton from "./DeleteEventButton.svelte";
import EventCardShell from "./EventCardShell.svelte";
import InitiativeStat from "./InitiativeStat.svelte";
import MeshDefenderSelect from "./MeshDefenderSelect.svelte";
import OpposedRollPanel from "./OpposedRollPanel.svelte";
import OpposedStagedDetails from "./OpposedStagedDetails.svelte";
import StagedCommitCard from "./StagedCommitCard.svelte";

type MaybePromise<T> = T | Promise<T>;

let {
	staged,
	stagedChildren = [],
	isGm = false,
	arrival = false,
	canSubmitOpposedRoll,
	controllingPlayerName,
	onCommitOpposed,
	onCommitSuccess,
	onCommitMovement,
	onCommitSimple,
	onCommitHack,
	onChangeMeshDefender,
	meshDefenderOptions = [],
	onCommitMeshAttack,
	onChangeMeshAttackDefense,
	meshAttackDamage,
	onMeshAttackDamageChange,
	onCommitSubversion,
	meshSubversionDraft,
	onSubversionDraftChange,
	onSetSubversionExceeds,
	onChangeSubversionDefender,
	onDelete,
	onOpposedRollChange,
	onResolutionChange,
	onSubmitOpposedRoll,
	onSubmitSuccessRoll,
	onSubmitMovementRoll,
	onSuccessRollChange,
	onToggleModifier,
	onSetRushSkill,
	onSubmitInitiativeRoll,
	onSubmitRechargeRoll,
	onSubmitHealingRoll,
	onCommitInitiative,
	onToggleSurprised,
	onSubmitStressSv,
	onSubmitStressWil,
	onSubmitStressCascade,
	onSubmitStressResponse,
	onSubmitStressShockHours,
	onPickShockDisorder,
	onToggleStressModifier,
	onCommitStressTest,
	onSubmitAreaAttackRoll,
	onSubmitAreaDefenseRoll,
	onSubmitAreaDamage,
	onSetAreaTarget,
	onCommitAreaAttack,
	opposedResolutions,
	opposedRolls,
	successRolls,
}: {
	staged: StagedEventView;
	stagedChildren?: StagedEventView[];
	isGm?: boolean;
	/** The staged card just appeared in the ledger — play the entrance. */
	arrival?: boolean;
	canSubmitOpposedRoll: (participant: RollParticipant) => boolean;
	controllingPlayerName: (participant: RollParticipant) => string;
	onCommitOpposed: (staged: StagedEventView) => void;
	onCommitSuccess: (stagedEventId: Id<"stagedEvents">) => void;
	onCommitMovement: (stagedEventId: Id<"stagedEvents">) => void;
	/** GM commits a simple single-commit staged kind (pool spend, reload, stand up). */
	onCommitSimple: (stagedEventId: Id<"stagedEvents">) => void;
	/** GM commits a staged mesh intrusion into its superevent (ADR-0023). */
	onCommitHack: (staged: StagedEventView) => void;
	/** GM sets a staged hack's defense (null = flat firewall) before commit. */
	onChangeMeshDefender: (
		staged: StagedEventView,
		defenderId: Id<"campaignCharacters"> | null,
	) => void;
	/** Characters the GM may pick as an active defender on a staged hack. */
	meshDefenderOptions?: {
		_id: Id<"campaignCharacters">;
		characterName: string;
	}[];
	/** GM commits a staged mesh attack into its superevent (ADR-0023). */
	onCommitMeshAttack: (staged: StagedEventView) => void;
	/** GM sets a staged attack's success-vs-opposed resolution before commit. */
	onChangeMeshAttackDefense: (
		staged: StagedEventView,
		mode: "local" | "remote",
		defenderId: Id<"campaignCharacters"> | null,
	) => void;
	/** The rolled 2d10 mesh-damage base per staged attack id: the per-die
	 * breakdown plus the running total. */
	meshAttackDamage: Record<
		string,
		{ dice: DamageDieEntry[]; total: number | undefined }
	>;
	onMeshAttackDamageChange: (
		stagedEventId: Id<"stagedEvents">,
		dice: DamageDieEntry[],
		total: number | undefined,
	) => void;
	/** GM commits a staged free-text subversion (ADR-0023). */
	onCommitSubversion: (staged: StagedEventView) => void;
	/** The GM's per-staged-subversion narration draft (description only). The
	 * within/exceeds call is persisted server-side, not held here, so the
	 * hacker's player sees the Hacking Test roll panel. */
	meshSubversionDraft: Record<string, { description: string }>;
	onSubversionDraftChange: (
		stagedEventId: Id<"stagedEvents">,
		draft: { description: string },
	) => void;
	/** GM persists the within/exceeds privilege call so the hacker's player sees
	 * the Hacking Test roll panel and can submit their own roll. */
	onSetSubversionExceeds: (staged: StagedEventView, exceeds: boolean) => void;
	/** GM sets the subversion Hacking Test's defense (null = flat firewall). */
	onChangeSubversionDefender: (
		staged: StagedEventView,
		defenderId: Id<"campaignCharacters"> | null,
	) => void;
	onSubmitInitiativeRoll: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
	) => void;
	/** A character's own 1d6 + allocation on their staged short-recharge row
	 * (CONTEXT: Recharge) — controller-or-GM, like any other roll. */
	onSubmitRechargeRoll: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
		allocation: { pool: string; points: number }[],
	) => void;
	/** A character's own 1d6 on a staged stress heal (CONTEXT: Mental healing)
	 * — controller-or-GM, like any other staged roll. The GM commits with
	 * `onCommitSimple` once the die is in. */
	onSubmitHealingRoll: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		dice: number[],
	) => void;
	onCommitInitiative: (stagedEventId: Id<"stagedEvents">) => void;
	onToggleSurprised: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		surprised: boolean,
	) => void;
	/** A character's own SV dice on their stress-test row (ADR-0029/ADR-0008). */
	onSubmitStressSv: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		dice: number[],
	) => MaybePromise<void>;
	/** A character's WIL-check roll on their stress-test row. */
	onSubmitStressWil: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
	) => MaybePromise<void>;
	/** A row's disorientation / acute-stress cascade check roll. */
	onSubmitStressCascade: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
	) => MaybePromise<void>;
	/** A row's 1d6 acute-stress response roll (after a failed acute check). */
	onSubmitStressResponse: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
	) => MaybePromise<void>;
	/** A row's 1d6 Shock hours roll, owed when the application crosses LUC. */
	onSubmitStressShockHours: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
	) => MaybePromise<void>;
	/** GM picks which disorder a Shock-staged gain inflicts (CONTEXT: Shock). */
	onPickShockDisorder: (
		stagedEventId: Id<"stagedEvents">,
		disorderName: string,
	) => void;
	/** GM arms/disarms a standing-modifier term on one row's WIL check. */
	onToggleStressModifier: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		modifierId: string,
		active: boolean,
	) => void;
	/** GM commits the whole stress situation once every row is resolved. */
	onCommitStressTest: (stagedEventId: Id<"stagedEvents">) => void;
	onSubmitAreaAttackRoll: (
		stagedEventId: Id<"stagedEvents">,
		roll: number,
	) => void;
	onSubmitAreaDefenseRoll: (
		stagedEventId: Id<"stagedEvents">,
		campaignCharacterId: Id<"campaignCharacters">,
		roll: number,
	) => void;
	onSubmitAreaDamage: (
		stagedEventId: Id<"stagedEvents">,
		target:
			| { kind: "character"; id: Id<"campaignCharacters"> }
			| { kind: "object"; id: Id<"environmentObjects"> },
		dice: number[],
	) => void;
	onSetAreaTarget: (
		stagedEventId: Id<"stagedEvents">,
		target:
			| { kind: "character"; id: Id<"campaignCharacters"> }
			| { kind: "object"; id: Id<"environmentObjects"> },
		included: boolean,
	) => void;
	onCommitAreaAttack: (stagedEventId: Id<"stagedEvents">) => void;
	onDelete?: (stagedEventId: Id<"stagedEvents">) => void;
	onOpposedRollChange: (
		stagedEventId: Id<"stagedEvents">,
		side: OpposedSide,
		value: number | undefined,
	) => void;
	onResolutionChange: (
		stagedEventId: Id<"stagedEvents">,
		resolution: OpposedResolutionState,
	) => void;
	onSubmitOpposedRoll: (staged: StagedEventView, side: OpposedSide) => void;
	onSubmitSuccessRoll: (stagedEventId: Id<"stagedEvents">) => void;
	onSubmitMovementRoll: (stagedEventId: Id<"stagedEvents">) => void;
	onSuccessRollChange: (
		stagedEventId: Id<"stagedEvents">,
		value: number | undefined,
	) => void;
	onSetRushSkill: (
		stagedEventId: Id<"stagedEvents">,
		skill: "Athletics" | "Free Fall" | "Pilot",
	) => void;
	onToggleModifier: (
		stagedEventId: Id<"stagedEvents">,
		modifierId: string,
		active: boolean,
	) => void;
	opposedResolutions: Record<string, OpposedResolutionState | undefined>;
	opposedRolls: Record<string, { attacker?: number; defender?: number }>;
	successRolls: Record<string, number | undefined>;
} = $props();

const opposedSides: OpposedSide[] = ["attacker", "defender"];

// Shared compact detail-box styling so staged controls read like the committed
// ledger detail blocks (SuccessLedgerDetails et al.).
const detailBox = "mt-2 rounded-sm border border-border bg-background/40 p-2.5";

type InitiativeRollParticipant = {
	campaignCharacterId: Id<"campaignCharacters">;
	characterName: string;
	controlledBy: Id<"users"> | null;
	initiativeStat: number;
	initiativeBreakdown?: InitiativeBreakdown;
	surprised: boolean;
	roll: number | null;
	rolledBy: "player" | "gm" | null;
};

// Per-participant initiative roll drafts, keyed by `${stagedId}:${ccId}`.
let initiativeDrafts = $state<Record<string, number | undefined>>({});
const initiativeKey = (stagedId: string, ccId: string) => `${stagedId}:${ccId}`;
function initiativeParticipants(
	event: StagedEventView,
): InitiativeRollParticipant[] {
	return (event.payload.participants ?? []) as InitiativeRollParticipant[];
}

const pendingNpcs = (participants: InitiativeRollParticipant[]) =>
	participants.filter((p) => p.controlledBy === null && p.roll === null);

// Roll every un-rolled NPC's 1d6 through the physics-authoritative dice
// overlay (ADR-0018) — one real die each — then submit each face through the
// normal initiative path. Never a silent server-side Math.random().
let rollingNpcs = $state(false);
async function autoRollNpcs(
	stagedEventId: Id<"stagedEvents">,
	participants: InitiativeRollParticipant[],
) {
	if (rollingNpcs) return;
	const npcs = pendingNpcs(participants);
	if (npcs.length === 0) return;
	rollingNpcs = true;
	try {
		const results = await diceRoller.roll(npcs.map(() => "d6" as const));
		npcs.forEach((npc, index) => {
			onSubmitInitiativeRoll(
				stagedEventId,
				npc.campaignCharacterId,
				results[index].value,
			);
		});
	} finally {
		rollingNpcs = false;
	}
}

// ── Recharge (CONTEXT: Recharge, ADR-0031) ──────────────────────────────────
// A staged short recharge: one row per participant. Each character's
// controller (or the GM) enters that row's own 1d6 and allocates the points;
// the GM commits once every row has rolled. Long recharges have no rolls and
// never stage — they commit straight from the composer.
type RechargeRowView = {
	campaignCharacterId: Id<"campaignCharacters">;
	characterName: string;
	bonus?: number;
	roll?: number | null;
	rolledBy?: "player" | "gm" | null;
	allocation?: { pool: string; poolLabel: string; points: number }[];
	/** Stage-time snapshot of the pools with points spent, for the inputs. */
	pools?: { pool: string; poolLabel: string; spent: number }[];
};

function rechargeRows(event: StagedEventView): RechargeRowView[] {
	return (event.payload.participants ?? []) as RechargeRowView[];
}

// Per-row roll + allocation drafts, keyed `${stagedId}:${ccId}` like the
// initiative drafts; each persists on Submit.
let rechargeRollDrafts = $state<Record<string, number | undefined>>({});
let rechargeAllocDrafts = $state<Record<string, Record<string, number>>>({});

function rechargeCap(row: RechargeRowView, draftKey: string): number {
	return (rechargeRollDrafts[draftKey] ?? 0) + (row.bonus ?? 0);
}

function rechargeAllocated(draftKey: string): number {
	return Object.values(rechargeAllocDrafts[draftKey] ?? {}).reduce(
		(sum, points) => sum + (points ?? 0),
		0,
	);
}

// The same caps the server enforces (fabrication at submit, live spent at
// commit), previewed locally so the Submit button cannot send an invalid row.
function rechargeDraftError(
	row: RechargeRowView,
	draftKey: string,
): string | null {
	if (rechargeRollDrafts[draftKey] === undefined) return null;
	for (const pool of row.pools ?? []) {
		const points = rechargeAllocDrafts[draftKey]?.[pool.pool] ?? 0;
		if (points > pool.spent)
			return `Only ${pool.spent} ${pool.poolLabel} spent — cannot restore ${points}.`;
	}
	const total = rechargeAllocated(draftKey);
	const cap = rechargeCap(row, draftKey);
	if (total > cap)
		return `${total} points allocated but only ${cap} recharged.`;
	return null;
}

function submitRechargeRow(
	stagedEventId: Id<"stagedEvents">,
	row: RechargeRowView,
	draftKey: string,
) {
	const roll = rechargeRollDrafts[draftKey];
	if (roll === undefined || rechargeDraftError(row, draftKey) !== null) return;
	const allocation = (row.pools ?? [])
		.map((pool) => ({
			pool: pool.pool,
			points: rechargeAllocDrafts[draftKey]?.[pool.pool] ?? 0,
		}))
		.filter((entry) => entry.points > 0);
	onSubmitRechargeRoll(
		stagedEventId,
		row.campaignCharacterId,
		roll,
		allocation,
	);
}

// ── Stress test (CONTEXT: Stress test, Mass test; ADR-0029) ────────────────
type StressTestWilView = {
	baseTarget: number;
	baseTargetSource: string;
	targetName: string;
	testTargetType: "aptitude";
	isDefaulting: boolean;
	modifiers: TestModifierSource[];
	roll: number | null;
	rolledBy: "player" | "gm" | null;
};

type StressCascadeView = {
	checkRoll: number | null;
	checkRolledBy: "player" | "gm" | null;
	responseRoll: number | null;
	responseRolledBy: "player" | "gm" | null;
};

type StressTestRowView = {
	campaignCharacterId: Id<"campaignCharacters">;
	characterName: string;
	controlledBy: Id<"users"> | null;
	/** The row's WIL check; null on a raw application. */
	wil: StressTestWilView | null;
	traumaThreshold: number | null;
	woundsTaken: number;
	traumaTaken: number;
	stressTakenAtStage: number;
	lucidity: number;
	insanityRating: number;
	shockHoursRoll: number | null;
	cascade: StressCascadeView | null;
	svDice: number[] | null;
	svTotal: number | null;
	rolledBy: "player" | "gm" | null;
};

function stressRows(event: StagedEventView): StressTestRowView[] {
	return (event.payload.rows ?? []) as StressTestRowView[];
}

// Preview of a rolled WIL check's outcome (the authoritative resolution
// happens server-side at commit with the same rules call).
function stressWilOutcome(wil: StressTestWilView): boolean | null {
	if (wil.roll === null) return null;
	try {
		return resolveSuccessTest({
			baseTarget: wil.baseTarget,
			modifiers: wil.modifiers,
			roll: wil.roll,
		}).isSuccess;
	} catch {
		return null;
	}
}

// Everything one row still owes and everything already knowable about it —
// the same math the server runs, so gating cannot drift (CONTEXT:
// Disorientation, Acute stress response).
type StressRowStatus = {
	traumas: number;
	acute: boolean;
	/** The cascade check's target, penalties included. */
	cascadeTarget: number;
	needsCascade: boolean;
	checkSuccess: boolean | null;
	needsResponse: boolean;
	/** This application carries the ego across Lucidity (CONTEXT: Shock). */
	shockFires: boolean;
	needsShockHours: boolean;
	/** This application carries the ego past the Insanity Rating — warn. */
	crossesInsanityRating: boolean;
	resolved: boolean;
};

function stressRowStatus(
	row: StressTestRowView,
	residual: StressResidual,
): StressRowStatus {
	const wilSuccess = row.wil ? stressWilOutcome(row.wil) : null;
	const rolled =
		(row.wil === null || row.wil.roll !== null) && row.svTotal !== null;
	let traumas = 0;
	let appliedStress = row.svTotal ?? 0;
	if (row.wil && wilSuccess !== null && row.svTotal !== null) {
		const application = resolveStressApplication({
			stressValue: row.svTotal,
			wilSuccess,
			residual,
			traumaThreshold: row.traumaThreshold ?? 0,
		});
		traumas = application.traumasInflicted;
		appliedStress = application.appliedStress;
	}
	const acute = traumas >= 2;
	const cascadeModifier = (row.woundsTaken + row.traumaTaken + traumas) * -10;
	const cascadeTarget = (row.wil?.baseTarget ?? 0) + cascadeModifier;
	const needsCascade = rolled && traumas >= 1 && row.cascade?.checkRoll == null;
	let checkSuccess: boolean | null = null;
	if (row.wil && row.cascade?.checkRoll != null) {
		try {
			checkSuccess = resolveSuccessTest({
				baseTarget: row.wil.baseTarget,
				modifiers: [
					{
						id: "cascade-health",
						label: "Wounds and trauma",
						source: "Current wounds and trauma",
						value: cascadeModifier,
					},
				],
				roll: row.cascade.checkRoll,
			}).isSuccess;
		} catch {
			checkSuccess = null;
		}
	}
	const needsResponse =
		rolled &&
		acute &&
		checkSuccess === false &&
		row.cascade?.responseRoll == null;
	const shockFires =
		rolled &&
		row.lucidity > 0 &&
		row.stressTakenAtStage < row.lucidity &&
		row.stressTakenAtStage + appliedStress >= row.lucidity;
	const needsShockHours = shockFires && row.shockHoursRoll === null;
	// Crossing the Insanity Rating warns loudly, never blocks (CONTEXT:
	// Insanity Rating) — the GM decides the ego's end via ego death.
	const crossesInsanityRating =
		rolled &&
		row.insanityRating > 0 &&
		row.stressTakenAtStage + appliedStress >= row.insanityRating;
	const resolved =
		rolled && !needsCascade && !needsResponse && !needsShockHours;
	return {
		traumas,
		acute,
		cascadeTarget,
		needsCascade,
		checkSuccess,
		needsResponse,
		shockFires,
		needsShockHours,
		crossesInsanityRating,
		resolved,
	};
}

/** The 1d6 acute-stress response bands ( ▶ EP2e p. 223 ). */
function stressResponseLabel(roll: number): string {
	if (roll <= 2) return "Fight";
	if (roll <= 4) return "Flight";
	return "Detachment";
}

// Per-row SV dice drafts and roll drafts, keyed `${stagedId}:${ccId}` — the
// same local-draft idiom as the initiative rows; each persists on Submit.
let stressDrafts = $state<
	Record<string, { dice: DamageDieEntry[]; total: number | undefined }>
>({});
let stressWilDrafts = $state<Record<string, number | undefined>>({});
let stressCascadeDrafts = $state<Record<string, number | undefined>>({});
let stressResponseDrafts = $state<Record<string, number | undefined>>({});
let stressShockDrafts = $state<Record<string, number | undefined>>({});

// ── Mental healing (CONTEXT: Mental healing) ────────────────────────────────
// A staged stress heal owes one 1d6, rolled here by the character's controller
// (or the GM) — dice never enter the composer (ADR-0008). Keyed by staged id.
let healingDieDrafts = $state<Record<string, number | undefined>>({});

function healSummaryLabel(
	heal:
		| { kind: "stress"; dice: number[] }
		| { kind: "trauma" }
		| { kind: "disorder"; disorderName: string },
): string {
	if (heal.kind === "stress") return "heal 1d6 stress";
	if (heal.kind === "disorder") return `heal ${heal.disorderName}`;
	return "heal one trauma";
}

// The GM's catalog pick for a Shock-staged disorder gain (CONTEXT: Shock).
const disorderOptions: ComboboxOption[] = disorders.map((disorder) => ({
	value: disorder.name,
	label: disorder.name,
	hint: disorder.triggers,
}));

const pendingStressNpcs = (
	rows: StressTestRowView[],
	residual: StressResidual,
) =>
	rows.filter(
		(row) =>
			row.controlledBy === null && !stressRowStatus(row, residual).resolved,
	);

// Roll every un-rolled NPC row through the physics dice overlay (ADR-0018) —
// WIL d100, the row's OWN SV dice, and any owed cascade check/response, each
// computed locally with the same rules calls the server runs — submitting
// through the normal per-row paths. Never a silent server-side Math.random().
let rollingStressNpcs = $state(false);
async function autoRollStressNpcs(event: StagedEventView) {
	if (rollingStressNpcs) return;
	const residual = (event.payload.residual ?? {
		kind: "none",
	}) as StressResidual;
	const npcs = pendingStressNpcs(stressRows(event), residual);
	if (npcs.length === 0) return;
	const sv = String(event.payload.sv ?? "");
	let sides: number[];
	try {
		sides = parseDamageFormula(sv).groups.flatMap((group) =>
			Array.from({ length: Math.max(0, group.count) }, () => group.sides),
		);
	} catch {
		return;
	}
	rollingStressNpcs = true;
	try {
		// Resolve each NPC front to back, tracking the rolled values locally so
		// the cascade need is known without waiting on the server round-trip.
		for (const npc of npcs) {
			let row = npc;
			if (row.wil !== null && row.wil.roll === null) {
				const [result] = await diceRoller.roll(["d100"]);
				await onSubmitStressWil(
					event._id,
					row.campaignCharacterId,
					result.value,
				);
				row = { ...row, wil: { ...row.wil, roll: result.value } };
			}
			if (row.svTotal === null) {
				const results = await diceRoller.roll(
					sides.map((side) => `d${side}` as DieType),
				);
				const rolled = results.map((result) => result.value);
				await onSubmitStressSv(event._id, row.campaignCharacterId, rolled);
				let modifier = 0;
				try {
					modifier = parseDamageFormula(sv).modifier;
				} catch {}
				row = {
					...row,
					svDice: rolled,
					svTotal: Math.max(
						0,
						rolled.reduce((sum, die) => sum + die, 0) + modifier,
					),
				};
			}
			let status = stressRowStatus(row, residual);
			if (status.needsCascade && row.cascade) {
				const [result] = await diceRoller.roll(["d100"]);
				await onSubmitStressCascade(
					event._id,
					row.campaignCharacterId,
					result.value,
				);
				row = {
					...row,
					cascade: { ...row.cascade, checkRoll: result.value },
				};
				status = stressRowStatus(row, residual);
			}
			if (status.needsResponse) {
				const [result] = await diceRoller.roll(["d6"]);
				await onSubmitStressResponse(
					event._id,
					row.campaignCharacterId,
					result.value,
				);
				row = {
					...row,
					cascade: row.cascade
						? { ...row.cascade, responseRoll: result.value }
						: row.cascade,
				};
				status = stressRowStatus(row, residual);
			}
			if (status.needsShockHours) {
				const [result] = await diceRoller.roll(["d6"]);
				await onSubmitStressShockHours(
					event._id,
					row.campaignCharacterId,
					result.value,
				);
			}
		}
	} finally {
		rollingStressNpcs = false;
	}
}

// The simple single-commit staged kinds (pool spend, reload, stand up) render
// through the event-kind registry; the roll-based kinds keep their bespoke
// branches below.
const compactSpatial = $derived(
	staged.kind === "position_changed" || staged.kind === "movement_declared"
		? compactSpatialEntry(
				staged.kind,
				staged.payload as Record<string, unknown>,
				true,
			)
		: null,
);

const stagedCommit = $derived(
	staged.kind === "movement_declared" && staged.payload.mode === "rush"
		? undefined
		: stagedCommitFor(staged),
);
</script>

{#if compactSpatial}
	<CompactSpatialEventRow
		{...compactSpatial}
		visibility={staged.visibility}
		staged
		{arrival}
		dataTest={staged.kind === "position_changed" ? "pending-position-change" : "pending-movement-declaration"}
		commitDataTest={staged.kind === "position_changed" ? "commit-position-change" : "commit-movement-declaration"}
		onCommit={isGm ? () => onCommitSimple(staged._id) : undefined}
		onDelete={isGm && onDelete ? () => onDelete(staged._id) : undefined}
	/>
{:else}
	<EventCardShell
		kind={staged.kind}
		title={String(staged.payload.title || staged.kind)}
		body={staged.payload.body ? String(staged.payload.body) : undefined}
		visibility={staged.visibility}
		staged
		{arrival}
	>
		{#snippet headerActions()}
			{#if isGm && onDelete}
				<DeleteEventButton
					dataTest="delete-staged-event"
					title="Delete this staged event?"
					description="This permanently removes the staged event and any pending rolls for it. This cannot be undone."
					onConfirm={() => onDelete(staged._id)}
				/>
			{/if}
		{/snippet}

		{#if staged.kind === "attack"}
			{@const opposedTest = stagedChildren.find((child) => child.kind === "opposed_test")}
			{@const damageEvent = stagedChildren.find((child) => child.kind === "damage_applied")}
			{@const somTest = stagedChildren.find((child) => child.kind === "success_test")}
			<div class="mt-3">
				<AttackStagedCard
					{staged}
					{opposedTest}
					{damageEvent}
					{somTest}
					{isGm}
					{canSubmitOpposedRoll}
					{controllingPlayerName}
				/>
			</div>
		{/if}

		{#if staged.kind === "success_test"}
			{@const pendingTest = staged.payload as SuccessTestView}
			{@const pendingRushSkill = staged.payload.purpose === "movement_rush" && !staged.payload.targetName}
			{@const successParticipant = { campaignCharacterId: staged.payload.campaignCharacterId as Id<"campaignCharacters"> | undefined, characterName: pendingTest.characterName }}
			{@const canSubmitSuccess = canSubmitOpposedRoll(successParticipant)}
			<div class={`${detailBox} text-sm`} data-test="pending-success-details">
				<p class="font-semibold">{pendingTest.characterName}</p>
				{#if pendingRushSkill}
					{#if isGm}
						<Select.Root
							type="single"
							onValueChange={(value) =>
							onSetRushSkill(staged._id, value as "Athletics" | "Free Fall" | "Pilot")}
						>
							<Select.Trigger
								aria-label="Rush skill"
								data-test="staged-rush-skill"
								>Choose Rush skill</Select.Trigger
							>
							<Select.Content>
								{#each ["Athletics", "Free Fall", "Pilot"] as skill}
									<Select.Item value={skill} label={skill}>{skill}</Select.Item>
								{/each}
							</Select.Content>
						</Select.Root>
					{:else}
						<p class="text-muted-foreground">
							Waiting for the GM to choose Athletics, Free Fall, or Pilot.
						</p>
					{/if}
				{:else}
					<TestTargetBreakdown
						report={testTargetBreakdownForView(pendingTest)}
						canToggle={isGm}
						onToggle={(modifierId, active) =>
						onToggleModifier(staged._id, modifierId, active)}
					/>
				{/if}
				{#if pendingTest.resultNotes}
					<p><strong>On success:</strong> {pendingTest.resultNotes}</p>
				{/if}
			</div>
			{#if !pendingRushSkill}
				{#if pendingTest.roll !== undefined}
					<div class="mt-3 flex flex-wrap items-end gap-3">
						<p
							class="text-success text-sm"
							data-test="pending-success-submitted"
						>
							Submitted roll {pendingTest.roll}
						</p>
						{#if isGm}
							<Button type="button" onclick={() => onCommitSuccess(staged._id)}>
								Commit roll
							</Button>
						{/if}
					</div>
				{:else if canSubmitSuccess}
					<div class="mt-3 flex flex-wrap items-end gap-3">
						<div class="grid gap-2">
							<Label for={`roll-${staged._id}`}>Roll</Label>
							<RollInput
								id={`roll-${staged._id}`}
								data-test="pending-success-roll"
								diceType="d100"
								bind:value={
									() => successRolls[staged._id],
									(value) => onSuccessRollChange(staged._id, value)
								}
								onSubmit={() => (isGm ? onCommitSuccess(staged._id) : onSubmitSuccessRoll(staged._id))}
							/>
						</div>
						<DiceRollButton
							data-test="dice-roll-success"
							dice={["d100"]}
							onRolled={([result]) => onSuccessRollChange(staged._id, result.value)}
						/>
						{#if isGm}
							<Button type="button" onclick={() => onCommitSuccess(staged._id)}>
								Commit roll
							</Button>
						{:else}
							<Button
								type="button"
								data-test="submit-success-roll"
								onclick={() => onSubmitSuccessRoll(staged._id)}
							>
								Submit roll
							</Button>
						{/if}
					</div>
				{:else}
					<p
						class="mt-3 text-muted-foreground text-sm"
						data-test="pending-success-waiting"
					>
						Waiting for {controllingPlayerName(successParticipant)} to roll
					</p>
				{/if}
			{/if}
		{/if}

		{#if staged.kind === "movement_declared" && staged.payload.mode === "rush"}
			{@const pendingMovement = staged.payload as SuccessTestView}
			{@const movementParticipant = { campaignCharacterId: staged.payload.campaignCharacterId as Id<"campaignCharacters"> | undefined, characterName: pendingMovement.characterName }}
			{@const canSubmitMovement = canSubmitOpposedRoll(movementParticipant)}
			<div class={`${detailBox} text-sm`} data-test="pending-movement-rush">
				<p class="font-semibold">
					{pendingMovement.characterName}
					rushes via {String(staged.payload.rushSkill)}
				</p>
				<TestTargetBreakdown
					report={testTargetBreakdownForView(pendingMovement)}
					canToggle={isGm}
					onToggle={(modifierId, active) =>
					onToggleModifier(staged._id, modifierId, active)}
				/>
				<p class="mt-2 font-mono text-xs">
					Full {String((staged.payload.rate as { full?: number }).full ?? 0)} m
					+ base
					{String((staged.payload.rate as { base?: number }).base ?? 0)}
					m per success tier
				</p>
			</div>
			{#if staged.payload.roll !== undefined}
				<div class="mt-3 flex flex-wrap items-end gap-3">
					<p
						class="text-success text-sm"
						data-test="pending-movement-roll-submitted"
					>
						Submitted Rush roll {String(staged.payload.roll)}
					</p>
					{#if isGm}
						<Button
							data-test="commit-movement-rush"
							type="button"
							onclick={() => onCommitMovement(staged._id)}
						>
							Commit Rush
						</Button>
					{/if}
				</div>
			{:else if canSubmitMovement}
				<div class="mt-3 flex flex-wrap items-end gap-3">
					<div class="grid gap-2">
						<Label for={`movement-roll-${staged._id}`}>Rush roll</Label>
						<RollInput
							id={`movement-roll-${staged._id}`}
							data-test="pending-movement-roll"
							diceType="d100"
							bind:value={
								() => successRolls[staged._id],
								(value) => onSuccessRollChange(staged._id, value)
							}
							onSubmit={() => (isGm ? onCommitMovement(staged._id) : onSubmitMovementRoll(staged._id))}
						/>
					</div>
					<DiceRollButton
						data-test="dice-roll-movement"
						dice={["d100"]}
						onRolled={([result]) => onSuccessRollChange(staged._id, result.value)}
					/>
					{#if isGm}
						<Button
							data-test="commit-movement-rush"
							type="button"
							onclick={() => onCommitMovement(staged._id)}
						>
							Commit Rush
						</Button>
					{:else}
						<Button
							data-test="submit-movement-roll"
							type="button"
							onclick={() => onSubmitMovementRoll(staged._id)}
						>
							Submit Rush roll
						</Button>
					{/if}
				</div>
			{:else}
				<p
					class="mt-3 text-muted-foreground text-sm"
					data-test="pending-movement-waiting"
				>
					Waiting for {controllingPlayerName(movementParticipant)} to roll
				</p>
			{/if}
		{/if}

		{#if stagedCommit}
			<StagedCommitCard
				view={stagedCommit}
				{isGm}
				onCommit={() => onCommitSimple(staged._id)}
			/>
		{/if}

		{#if staged.kind === "opposed_test"}
			<div class={detailBox}>
				<OpposedStagedDetails
					{staged}
					{isGm}
					{canSubmitOpposedRoll}
					{controllingPlayerName}
					rolls={opposedRolls[staged._id]}
					resolution={opposedResolutions[staged._id]}
					onRollChange={(side, value) =>
					onOpposedRollChange(staged._id, side, value)}
					onSubmitRoll={(side) => onSubmitOpposedRoll(staged, side)}
					onResolutionChange={(resolution) =>
					onResolutionChange(staged._id, resolution)}
					onCommit={() => onCommitOpposed(staged)}
				/>
			</div>
		{/if}

		{#if staged.kind === "mesh_intrusion"}
			{@const stagedPayload = staged.payload as Record<string, unknown>}
			{@const defender = (stagedPayload.defender ?? {}) as Record<string, unknown>}
			<div class={`${detailBox} grid gap-3`} data-test="pending-mesh-intrusion">
				<p class="font-semibold">Pending hack — opposed Infosec</p>

				{#if isGm}
					<MeshDefenderSelect
						{defender}
						options={meshDefenderOptions}
						onChange={(defenderId) => onChangeMeshDefender(staged, defenderId)}
					/>
				{/if}

				<div class="grid gap-3 md:grid-cols-2">
					{#each opposedSides as side}
						{@const participant = opposedParticipantView(stagedPayload[side])}
						<OpposedRollPanel
							{staged}
							{side}
							{participant}
							testPrefix="mesh"
							canSubmit={canSubmitOpposedRoll(participant)}
							waitingForName={controllingPlayerName(participant)}
							rollValue={opposedRolls[staged._id]?.[side]}
							onRollChange={(value) =>
							onOpposedRollChange(staged._id, side, value)}
							onSubmit={() => onSubmitOpposedRoll(staged, side)}
						/>
					{/each}
				</div>

				{#if isGm}
					<Button
						type="button"
						data-test="commit-hack"
						onclick={() => onCommitHack(staged)}
						>Commit hack</Button
					>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "mesh_attack"}
			{@const stagedPayload = staged.payload as Record<string, unknown>}
			{@const defender = (stagedPayload.defender ?? null) as Record<
			string,
			unknown
		> | null}
			{@const opposed = Boolean(defender)}
			{@const resolutionValue = defender?.active
			? String(defender.campaignCharacterId)
			: ((stagedPayload.mode as string) ?? (opposed ? "remote" : "local"))}
			{@const attackSides = (opposed
			? ["attacker", "defender"]
			: ["attacker"]) as OpposedSide[]}
			{@const preview = meshAttackPreview(stagedPayload)}
			{@const hit = preview?.hit === true}
			<div class={`${detailBox} grid gap-3`} data-test="pending-mesh-attack">
				<p class="font-semibold">Pending mesh attack</p>

				{#if isGm}
					<div class="grid gap-1.5" data-test="mesh-attack-resolution">
						<Label>Resolution</Label>
						<Select.Root
							type="single"
							value={resolutionValue}
							onValueChange={(value) => {
							if (value === "local")
								onChangeMeshAttackDefense(staged, "local", null);
							else if (value === "remote")
								onChangeMeshAttackDefense(staged, "remote", null);
							else
								onChangeMeshAttackDefense(
									staged,
									"remote",
									value as Id<"campaignCharacters">,
								);
						}}
						>
							<Select.Trigger
								class="w-full justify-between"
								data-test="mesh-attack-resolution-trigger"
							>
								<span>
									{#if defender?.active}
										{String(defender.characterName)}
									{:else if resolutionValue === "remote"}
										Remote — opposed firewall
									{:else}
										Local — success test
									{/if}
								</span>
							</Select.Trigger>
							<Select.Content>
								<Select.Item value="local" label="Local — success test"
									>Local — success test</Select.Item
								>
								<Select.Item value="remote" label="Remote — opposed firewall"
									>Remote — opposed firewall</Select.Item
								>
								{#each meshDefenderOptions as option (option._id)}
									<Select.Item value={option._id} label={option.characterName}
										>Defend: {option.characterName}</Select.Item
									>
								{/each}
							</Select.Content>
						</Select.Root>
					</div>
				{/if}

				<div class="grid gap-3 md:grid-cols-2">
					{#each attackSides as side}
						{@const participant = opposedParticipantView(stagedPayload[side])}
						<OpposedRollPanel
							{staged}
							{side}
							{participant}
							testPrefix="mesh-attack"
							canSubmit={canSubmitOpposedRoll(participant)}
							waitingForName={controllingPlayerName(participant)}
							rollValue={opposedRolls[staged._id]?.[side]}
							onRollChange={(value) =>
							onOpposedRollChange(staged._id, side, value)}
							onSubmit={() => onSubmitOpposedRoll(staged, side)}
						/>
					{/each}
				</div>

				{#if preview}
					<p
						class="rounded-sm bg-background/40 p-3 text-sm"
						data-test="mesh-attack-preview"
					>
						<strong>{hit ? "Hit" : "Miss"}</strong>
						· {preview.resolutionReason}
					</p>
				{/if}

				{#if isGm}
					{#if hit}
						<div class="grid gap-1.5" data-test="mesh-attack-damage">
							<Label>Mesh damage base (2d10)</Label>
							<DamageDiceRoller
								damage="2d10"
								value={meshAttackDamage[staged._id]?.dice ?? []}
								onChange={(dice, total) =>
								onMeshAttackDamageChange(staged._id, dice, total)}
							/>
						</div>
					{/if}
					<div class="flex items-center gap-3">
						<Button
							type="button"
							disabled={!preview ||
							(hit && meshAttackDamage[staged._id]?.total === undefined)}
							data-test="commit-mesh-attack"
							onclick={() => onCommitMeshAttack(staged)}
							>Commit mesh attack</Button
						>
						{#if preview && !hit}
							<Badge variant="secondary">Miss — commits with no damage</Badge>
						{/if}
					</div>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "mesh_subversion"}
			{@const stagedPayload = staged.payload as Record<string, unknown>}
			{@const exceeds = stagedPayload.exceedsPrivilege === true}
			{@const defender = (stagedPayload.defender ?? {}) as Record<string, unknown>}
			{@const descriptionDraft = meshSubversionDraft[staged._id]?.description ?? ""}
			<div
				class={`${detailBox} grid gap-3`}
				data-test="pending-mesh-subversion"
			>
				<p class="font-semibold">
					Pending subversion · {String(stagedPayload.nodeName ?? "")}
				</p>

				{#if isGm}
					<div class="grid gap-1.5">
						<Label for={`subversion-desc-${staged._id}`}
							>Narration (free text)</Label
						>
						<Textarea
							id={`subversion-desc-${staged._id}`}
							data-test="mesh-subversion-description"
							placeholder="Describe what the hacker does…"
							value={descriptionDraft}
							oninput={(event) =>
							onSubversionDraftChange(staged._id, {
								description: event.currentTarget.value,
							})}
						/>
					</div>
					<!-- The within/exceeds call persists immediately (not GM-local draft)
				     so the hacker's player sees the Hacking Test roll panel appear and
				     can submit their own roll, like any opposed test. -->
					<ButtonGroup.Root data-test="mesh-subversion-privilege">
						<Button
							type="button"
							variant={!exceeds ? "default" : "outline"}
							data-test="mesh-subversion-within"
							onclick={() => onSetSubversionExceeds(staged, false)}
							>Within privilege</Button
						>
						<Button
							type="button"
							variant={exceeds ? "default" : "outline"}
							data-test="mesh-subversion-exceeds"
							onclick={() => onSetSubversionExceeds(staged, true)}
							>Exceeds — Hacking Test</Button
						>
					</ButtonGroup.Root>
				{/if}

				{#if exceeds}
					{#if isGm}
						<MeshDefenderSelect
							{defender}
							options={meshDefenderOptions}
							onChange={(defenderId) =>
							onChangeSubversionDefender(staged, defenderId)}
						/>
					{/if}
					<div class="grid gap-3 md:grid-cols-2">
						{#each opposedSides as side}
							{@const participant = opposedParticipantView(stagedPayload[side])}
							<OpposedRollPanel
								{staged}
								{side}
								{participant}
								testPrefix="subversion"
								canSubmit={canSubmitOpposedRoll(participant)}
								waitingForName={controllingPlayerName(participant)}
								rollValue={opposedRolls[staged._id]?.[side]}
								onRollChange={(value) =>
								onOpposedRollChange(staged._id, side, value)}
								onSubmit={() => onSubmitOpposedRoll(staged, side)}
							/>
						{/each}
					</div>
				{/if}

				{#if isGm}
					<Button
						type="button"
						data-test="commit-subversion"
						onclick={() => onCommitSubversion(staged)}
						>Commit subversion</Button
					>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "initiative"}
			{@const participants = initiativeParticipants(staged)}
			{@const allRolled = participants.length > 0 && participants.every((p) => p.roll !== null)}
			<div class={`${detailBox} grid gap-3`} data-test="pending-initiative">
				<p class="font-semibold">Roll initiative (1d6 + Init)</p>
				<div class="grid gap-2" data-test="initiative-rollers">
					{#each participants as participant}
						{@const rollParticipant = { campaignCharacterId: participant.campaignCharacterId, characterName: participant.characterName, controlledBy: participant.controlledBy }}
						{@const canSubmit = canSubmitOpposedRoll(rollParticipant)}
						{@const effectiveBreakdown = participant.initiativeBreakdown ? withSurprised(participant.initiativeBreakdown, participant.surprised) : undefined}
						{@const effectiveStat = effectiveBreakdown?.stat ?? participant.initiativeStat + (participant.surprised ? SURPRISED_INITIATIVE_MODIFIER : 0)}
						<div
							class="flex flex-wrap items-center gap-2"
							data-test={`initiative-participant-${participant.campaignCharacterId}`}
						>
							<span class="min-w-0 truncate font-medium">
								{participant.characterName}
							</span>
							{#if isGm}
								<Label
									class="flex shrink-0 items-center gap-1.5 text-2xs text-muted-foreground"
									title="Surprised: −3 to this combatant's Initiative (caught off-guard at combat start)"
								>
									<Checkbox
										data-test={`initiative-surprised-${participant.campaignCharacterId}`}
										checked={participant.surprised}
										onchange={(event) =>
										onToggleSurprised(staged._id, participant.campaignCharacterId, event.currentTarget.checked)}
									/>
									Surprised
								</Label>
							{/if}
							<span class="ml-auto shrink-0 text-2xs text-muted-foreground">
								Init
								<InitiativeStat
									breakdown={effectiveBreakdown}
									stat={effectiveStat}
								/>
							</span>
							{#if participant.roll !== null}
								<span
									class="text-success text-sm"
									data-test={`initiative-submitted-${participant.campaignCharacterId}`}
								>
									Rolled
									{participant.roll}
								</span>
							{:else if canSubmit}
								<RollInput
									id={`initiative-roll-${participant.campaignCharacterId}`}
									data-test={`initiative-roll-${participant.campaignCharacterId}`}
									diceType="d6"
									bind:value={
										() => initiativeDrafts[initiativeKey(staged._id, participant.campaignCharacterId)],
										(value) => (initiativeDrafts[initiativeKey(staged._id, participant.campaignCharacterId)] = value)
									}
									onSubmit={() => {
									const draft = initiativeDrafts[initiativeKey(staged._id, participant.campaignCharacterId)];
									if (draft !== undefined)
										onSubmitInitiativeRoll(staged._id, participant.campaignCharacterId, draft);
								}}
								/>
								<DiceRollButton
									data-test={`dice-roll-initiative-${participant.campaignCharacterId}`}
									dice={["d6"]}
									onRolled={([result]) =>
									(initiativeDrafts[
										initiativeKey(staged._id, participant.campaignCharacterId)
									] = result.value)}
								/>
								<Button
									type="button"
									data-test={`submit-initiative-${participant.campaignCharacterId}`}
									disabled={initiativeDrafts[initiativeKey(staged._id, participant.campaignCharacterId)] === undefined}
									onclick={() => {
									const draft = initiativeDrafts[initiativeKey(staged._id, participant.campaignCharacterId)];
									if (draft !== undefined)
										onSubmitInitiativeRoll(staged._id, participant.campaignCharacterId, draft);
								}}
								>
									Roll
								</Button>
							{:else}
								<span
									class="text-muted-foreground text-sm"
									data-test="waiting-roll"
								>
									Waiting for {controllingPlayerName(rollParticipant)}
								</span>
							{/if}
						</div>
					{/each}
				</div>
				{#if isGm}
					<div class="flex flex-wrap gap-2">
						<Button
							type="button"
							variant="outline"
							data-test="auto-roll-npcs"
							disabled={rollingNpcs || pendingNpcs(participants).length === 0}
							onclick={() => void autoRollNpcs(staged._id, participants)}
						>
							<Dices />
							Roll NPCs
						</Button>
						<Button
							type="button"
							data-test="commit-initiative"
							disabled={!allRolled}
							onclick={() => onCommitInitiative(staged._id)}
						>
							Commit initiative
						</Button>
					</div>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "pool_recharged"}
			{@const rows = rechargeRows(staged)}
			{@const allRolled = rows.length > 0 && rows.every((row) => typeof row.roll === "number")}
			<div class={`${detailBox} grid gap-3`} data-test="pending-recharge">
				<p class="font-semibold">Short recharge — roll 1d6 and allocate</p>
				<div class="grid gap-2" data-test="recharge-rollers">
					{#each rows as row (row.campaignCharacterId)}
						{@const rollParticipant = { campaignCharacterId: row.campaignCharacterId, characterName: row.characterName }}
						{@const canSubmit = canSubmitOpposedRoll(rollParticipant)}
						{@const draftKey = initiativeKey(staged._id, row.campaignCharacterId)}
						{@const draftError = rechargeDraftError(row, draftKey)}
						<div
							class="grid gap-2 rounded-sm border border-border bg-background/40 p-2.5"
							data-test={`recharge-row-${row.campaignCharacterId}`}
						>
							<div class="flex flex-wrap items-center gap-2">
								<span class="min-w-0 truncate font-medium">
									{row.characterName}
								</span>
								{#if (row.bonus ?? 0) > 0}
									<span class="text-2xs text-muted-foreground"
										>+{row.bonus}
										bonus</span
									>
								{/if}
								{#if typeof row.roll === "number"}
									<span
										class="ml-auto text-success text-sm"
										data-test={`recharge-submitted-${row.campaignCharacterId}`}
									>
										Rolled {row.roll}
										—
										{#if row.allocation?.length}
											{row.allocation
											.map((entry) => `+${entry.points} ${entry.poolLabel}`)
											.join(", ")}
										{:else}
											no points allocated
										{/if}
									</span>
								{/if}
							</div>
							{#if row.roll === null || row.roll === undefined}
								{#if canSubmit}
									<div class="flex flex-wrap items-end gap-2">
										<div class="grid gap-1">
											<Label for={`recharge-roll-${row.campaignCharacterId}`}
												>Roll (1d6)</Label
											>
											<RollInput
												id={`recharge-roll-${row.campaignCharacterId}`}
												data-test={`recharge-roll-${row.campaignCharacterId}`}
												diceType="d6"
												class="w-14"
												bind:value={
													() => rechargeRollDrafts[draftKey],
													(value) => (rechargeRollDrafts[draftKey] = value)
												}
											/>
										</div>
										<DiceRollButton
											data-test={`dice-roll-recharge-${row.campaignCharacterId}`}
											dice={["d6"]}
											onRolled={([result]) => (rechargeRollDrafts[draftKey] = result.value)}
										/>
										{#if (row.pools ?? []).length === 0}
											<p
												class="pb-2 text-muted-foreground text-sm"
												data-test={`recharge-nothing-spent-${row.campaignCharacterId}`}
											>
												Nothing spent — any recharged points are lost.
											</p>
										{:else}
											{#each row.pools ?? [] as pool (pool.pool)}
												<div class="grid gap-1">
													<Label
														for={`recharge-alloc-${row.campaignCharacterId}-${pool.pool}`}
														>{pool.poolLabel}
														(spent {pool.spent})</Label
													>
													<!-- Allocation is a chosen quantity, not a roll —
												     a plain number input is correct here. -->
													<Input
														id={`recharge-alloc-${row.campaignCharacterId}-${pool.pool}`}
														data-test={`recharge-alloc-${row.campaignCharacterId}-${pool.pool}`}
														type="number"
														min="0"
														max={pool.spent}
														class="w-16"
														bind:value={
															() => rechargeAllocDrafts[draftKey]?.[pool.pool] ?? 0,
															(value) => (rechargeAllocDrafts[draftKey] = { ...rechargeAllocDrafts[draftKey], [pool.pool]: Math.max(0, Math.trunc(Number(value) || 0)) })
														}
													/>
												</div>
											{/each}
											<p class="pb-2 text-muted-foreground text-xs">
												{rechargeAllocated(draftKey)}
												of {rechargeCap(row, draftKey)} allocated
											</p>
										{/if}
										<Button
											type="button"
											data-test={`submit-recharge-${row.campaignCharacterId}`}
											disabled={rechargeRollDrafts[draftKey] === undefined || draftError !== null}
											onclick={() => submitRechargeRow(staged._id, row, draftKey)}
										>
											Submit
										</Button>
									</div>
									{#if draftError}
										<p
											class="text-destructive text-sm"
											data-test={`recharge-error-${row.campaignCharacterId}`}
										>
											{draftError}
										</p>
									{/if}
								{:else}
									<span
										class="text-muted-foreground text-sm"
										data-test="recharge-waiting"
									>
										Waiting for {controllingPlayerName(rollParticipant)}
									</span>
								{/if}
							{/if}
						</div>
					{/each}
				</div>
				{#if isGm}
					<Button
						type="button"
						data-test="commit-recharge"
						disabled={!allRolled}
						onclick={() => onCommitSimple(staged._id)}
					>
						Commit recharge
					</Button>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "mental_healing"}
			{@const heal = (staged.payload.heal ?? { kind: "stress", dice: [] }) as { kind: "stress"; dice: number[] } | { kind: "trauma" } | { kind: "disorder"; disorderName: string }}
			{@const campaignCharacterId = staged.payload.campaignCharacterId as Id<"campaignCharacters">}
			{@const characterName = String(staged.payload.characterName ?? "")}
			{@const rollParticipant = { campaignCharacterId, characterName }}
			{@const canSubmit = canSubmitOpposedRoll(rollParticipant)}
			{@const needsRoll = heal.kind === "stress"}
			{@const rolled = heal.kind === "stress" && heal.dice.length > 0}
			<div class={`${detailBox} grid gap-3`} data-test="pending-mental-healing">
				<div class="flex flex-wrap items-center gap-2">
					<Badge variant="stress"
						>{String(staged.payload.methodLabel ?? "")}</Badge
					>
					<span class="font-medium"
						>{characterName}
						· {healSummaryLabel(heal)}</span
					>
					{#if staged.payload.timeframe}
						<span class="font-mono text-2xs text-muted-foreground"
							>{String(staged.payload.timeframe)}</span
						>
					{/if}
				</div>

				{#if staged.payload.orderWarning}
					<!-- Order of treatment: stress → traumas → disorders. Warn, never block. -->
					<p class="text-xs text-stress" data-test="healing-staged-warning">
						⚠ {String(staged.payload.orderWarning)}
					</p>
				{/if}

				{#if !needsRoll}
					<!-- Trauma/disorder heals carry no roll — they normally commit straight
				     from the composer; this is only reachable if that commit failed. -->
					{""}
				{:else if rolled}
					<span class="text-success text-sm" data-test="healing-staged-rolled">
						Rolled [{(heal as { dice: number[] }).dice.join(", ")}]
					</span>
				{:else if canSubmit}
					<div class="flex flex-wrap items-end gap-2">
						<div class="grid gap-1">
							<Label for={`healing-die-${staged._id}`}
								>Healing roll (1d6)</Label
							>
							<RollInput
								id={`healing-die-${staged._id}`}
								data-test="healing-staged-die"
								diceType="d6"
								class="w-14"
								bind:value={
									() => healingDieDrafts[staged._id],
									(value) => (healingDieDrafts[staged._id] = value)
								}
								onSubmit={() => {
								const draft = healingDieDrafts[staged._id];
								if (draft !== undefined)
									onSubmitHealingRoll(staged._id, campaignCharacterId, [draft]);
							}}
							/>
						</div>
						<DiceRollButton
							data-test="dice-roll-healing"
							dice={["d6"]}
							onRolled={([result]) => (healingDieDrafts[staged._id] = result.value)}
						/>
						<Button
							type="button"
							data-test="submit-healing-roll"
							disabled={healingDieDrafts[staged._id] === undefined}
							onclick={() => {
							const draft = healingDieDrafts[staged._id];
							if (draft !== undefined)
								onSubmitHealingRoll(staged._id, campaignCharacterId, [draft]);
						}}
						>
							Submit roll
						</Button>
					</div>
				{:else}
					<span
						class="text-muted-foreground text-sm"
						data-test="healing-staged-waiting"
					>
						Waiting for {controllingPlayerName(rollParticipant)} to roll
					</span>
				{/if}

				{#if isGm}
					<Button
						class="w-fit"
						type="button"
						data-test="commit-healing"
						disabled={needsRoll && !rolled}
						onclick={() => onCommitSimple(staged._id)}
					>
						Commit healing
					</Button>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "area_attack"}
			<AreaStagedCard
				{staged}
				{isGm}
				{canSubmitOpposedRoll}
				{controllingPlayerName}
				onSubmitAttack={onSubmitAreaAttackRoll}
				onSubmitDefense={onSubmitAreaDefenseRoll}
				onSubmitDamage={onSubmitAreaDamage}
				onSetTarget={onSetAreaTarget}
				onCommit={onCommitAreaAttack}
			/>
		{/if}

		{#if staged.kind === "stress_test"}
			{@const rows = stressRows(staged)}
			{@const residual = (staged.payload.residual ?? { kind: "none" }) as StressResidual}
			{@const allRowsResolved = rows.length > 0 && rows.every((row) => stressRowStatus(row, residual).resolved)}
			{@const categoryLabel = STRESS_CATEGORY_LABELS[staged.payload.category as StressCategory] ?? String(staged.payload.category ?? "")}
			<div class={`${detailBox} grid gap-3`} data-test="pending-stress-test">
				<p class="font-semibold">
					Stress test · {categoryLabel} · SV {String(staged.payload.sv ?? "")}
					{formatStressResidual(residual)}
					{#if staged.payload.raw === true}
						<span class="font-mono text-2xs text-muted-foreground">(raw)</span>
					{/if}
				</p>
				<div class="grid gap-2" data-test="stress-rows">
					{#each rows as row (row.campaignCharacterId)}
						{@const rollParticipant = { campaignCharacterId: row.campaignCharacterId, characterName: row.characterName }}
						{@const canSubmit = canSubmitOpposedRoll(rollParticipant)}
						{@const draftKey = initiativeKey(staged._id, row.campaignCharacterId)}
						{@const draft = stressDrafts[draftKey]}
						{@const wilRolled = row.wil === null || row.wil.roll !== null}
						{@const rowStatus = stressRowStatus(row, residual)}
						<div
							class="grid gap-2 rounded-sm border border-border bg-background/40 p-2.5"
							data-test={`stress-row-${row.campaignCharacterId}`}
						>
							<div class="flex flex-wrap items-center gap-2">
								<span class="min-w-0 truncate font-medium">
									{row.characterName}
								</span>
								{#if row.wil?.roll !== null && row.wil !== null}
									{@const success = stressWilOutcome(row.wil)}
									<span
										class={`text-sm ${success ? "text-success" : "text-destructive"}`}
										data-test={`stress-wil-outcome-${row.campaignCharacterId}`}
									>
										WIL {row.wil.roll} — {success ? "Success" : "Failure"}
									</span>
								{/if}
								{#if row.svTotal !== null}
									<span
										class="ml-auto text-success text-sm"
										data-test={`stress-rolled-${row.campaignCharacterId}`}
									>
										Rolled [{(row.svDice ?? []).join(", ")}] →
										{row.svTotal}
										SV
									</span>
								{/if}
							</div>

							<!-- Step 1 · the row's WIL check: itemized breakdown + d100 entry
						     (player-enterable; the GM fills any row). -->
							{#if row.wil !== null && row.wil.roll === null}
								<TestTargetBreakdown
									report={testTargetBreakdownForView(row.wil)}
									canToggle={isGm}
									onToggle={(modifierId, active) =>
									onToggleStressModifier(staged._id, row.campaignCharacterId, modifierId, active)}
								/>
								{#if canSubmit}
									<div class="flex flex-wrap items-end gap-2">
										<RollInput
											id={`stress-wil-${row.campaignCharacterId}`}
											data-test={`stress-wil-roll-${row.campaignCharacterId}`}
											diceType="d100"
											bind:value={
												() => stressWilDrafts[draftKey],
												(value) => (stressWilDrafts[draftKey] = value)
											}
											onSubmit={() => {
											const rollDraft = stressWilDrafts[draftKey];
											if (rollDraft !== undefined)
												onSubmitStressWil(staged._id, row.campaignCharacterId, rollDraft);
										}}
										/>
										<DiceRollButton
											data-test={`dice-roll-stress-wil-${row.campaignCharacterId}`}
											dice={["d100"]}
											onRolled={([result]) => (stressWilDrafts[draftKey] = result.value)}
										/>
										<Button
											type="button"
											data-test={`submit-stress-wil-${row.campaignCharacterId}`}
											disabled={stressWilDrafts[draftKey] === undefined}
											onclick={() => {
											const rollDraft = stressWilDrafts[draftKey];
											if (rollDraft !== undefined)
												onSubmitStressWil(staged._id, row.campaignCharacterId, rollDraft);
										}}
										>
											Submit WIL
										</Button>
									</div>
								{:else}
									<span
										class="text-muted-foreground text-sm"
										data-test="stress-waiting"
									>
										Waiting for {controllingPlayerName(rollParticipant)}
									</span>
								{/if}
							{/if}

							<!-- Step 2 · the row's own SV dice (after the WIL check on the
						     tested path; immediately on raw). -->
							{#if wilRolled && row.svTotal === null}
								{#if canSubmit}
									<div class="flex flex-wrap items-end gap-2">
										<DamageDiceRoller
											damage={String(staged.payload.sv ?? "")}
											value={draft?.dice ?? []}
											onChange={(dice, total) => {
											stressDrafts[draftKey] = { dice, total };
										}}
										/>
										<Button
											type="button"
											data-test={`submit-stress-sv-${row.campaignCharacterId}`}
											disabled={draft?.total === undefined}
											onclick={() => {
											const entered = stressDrafts[draftKey];
											if (entered?.total === undefined) return;
											onSubmitStressSv(
												staged._id,
												row.campaignCharacterId,
												entered.dice.map((die) => die.value ?? 0),
											);
										}}
										>
											Submit
										</Button>
									</div>
								{:else}
									<span
										class="text-muted-foreground text-sm"
										data-test="stress-waiting"
									>
										Waiting for {controllingPlayerName(rollParticipant)}
									</span>
								{/if}
							{/if}

							<!-- Step 3 · the consequence cascade (CONTEXT: Disorientation,
						     Acute stress response): traumas trigger a WIL check; an acute
						     failure rolls the 1d6 response. Required before commit. -->
							{#if row.cascade}
								{#if row.cascade.checkRoll !== null}
									<p
										class={`text-sm ${rowStatus.checkSuccess ? "text-success" : "text-destructive"}`}
										data-test={`stress-cascade-outcome-${row.campaignCharacterId}`}
									>
										{rowStatus.acute ? "Acute stress" : "Disorientation"}
										check
										{row.cascade.checkRoll}
										vs {rowStatus.cascadeTarget} —
										{rowStatus.checkSuccess ? "Success" : "Failure"}
										{#if row.cascade.responseRoll !== null}
											· Response {row.cascade.responseRoll}:
											{stressResponseLabel(row.cascade.responseRoll)}
										{/if}
									</p>
								{/if}
								{#if rowStatus.needsCascade}
									{#if canSubmit}
										<div class="flex flex-wrap items-end gap-2">
											<span class="text-sm">
												{rowStatus.acute ? "Acute stress" : "Disorientation"}
												check (WIL vs {rowStatus.cascadeTarget})
											</span>
											<RollInput
												id={`stress-cascade-${row.campaignCharacterId}`}
												data-test={`stress-cascade-roll-${row.campaignCharacterId}`}
												diceType="d100"
												bind:value={
													() => stressCascadeDrafts[draftKey],
													(value) => (stressCascadeDrafts[draftKey] = value)
												}
												onSubmit={() => {
												const rollDraft = stressCascadeDrafts[draftKey];
												if (rollDraft !== undefined)
													onSubmitStressCascade(staged._id, row.campaignCharacterId, rollDraft);
											}}
											/>
											<DiceRollButton
												data-test={`dice-roll-stress-cascade-${row.campaignCharacterId}`}
												dice={["d100"]}
												onRolled={([result]) => (stressCascadeDrafts[draftKey] = result.value)}
											/>
											<Button
												type="button"
												data-test={`submit-stress-cascade-${row.campaignCharacterId}`}
												disabled={stressCascadeDrafts[draftKey] === undefined}
												onclick={() => {
												const rollDraft = stressCascadeDrafts[draftKey];
												if (rollDraft !== undefined)
													onSubmitStressCascade(staged._id, row.campaignCharacterId, rollDraft);
											}}
											>
												Submit check
											</Button>
										</div>
									{:else}
										<span
											class="text-muted-foreground text-sm"
											data-test="stress-waiting"
										>
											Waiting for {controllingPlayerName(rollParticipant)}
										</span>
									{/if}
								{/if}
								{#if rowStatus.needsResponse}
									{#if canSubmit}
										<div class="flex flex-wrap items-end gap-2">
											<span class="text-sm">
												Acute stress response (1d6: 1–2 Fight · 3–4 Flight · 5–6
												Detachment)
											</span>
											<RollInput
												id={`stress-response-${row.campaignCharacterId}`}
												data-test={`stress-response-roll-${row.campaignCharacterId}`}
												diceType="d6"
												bind:value={
													() => stressResponseDrafts[draftKey],
													(value) => (stressResponseDrafts[draftKey] = value)
												}
												onSubmit={() => {
												const rollDraft = stressResponseDrafts[draftKey];
												if (rollDraft !== undefined)
													onSubmitStressResponse(staged._id, row.campaignCharacterId, rollDraft);
											}}
											/>
											<DiceRollButton
												data-test={`dice-roll-stress-response-${row.campaignCharacterId}`}
												dice={["d6"]}
												onRolled={([result]) => (stressResponseDrafts[draftKey] = result.value)}
											/>
											<Button
												type="button"
												data-test={`submit-stress-response-${row.campaignCharacterId}`}
												disabled={stressResponseDrafts[draftKey] === undefined}
												onclick={() => {
												const rollDraft = stressResponseDrafts[draftKey];
												if (rollDraft !== undefined)
													onSubmitStressResponse(staged._id, row.campaignCharacterId, rollDraft);
											}}
											>
												Submit response
											</Button>
										</div>
									{:else}
										<span
											class="text-muted-foreground text-sm"
											data-test="stress-waiting"
										>
											Waiting for {controllingPlayerName(rollParticipant)}
										</span>
									{/if}
								{/if}
							{/if}

							<!-- Crossing the Insanity Rating warns loudly, never blocks: only
						     the GM ends the ego, via ego death (CONTEXT: Insanity Rating). -->
							{#if rowStatus.crossesInsanityRating}
								<p
									class="rounded-sm border border-wound/40 bg-wound/10 p-2 text-sm font-semibold text-wound"
									data-test={`stress-ir-warning-${row.campaignCharacterId}`}
								>
									⚠ This carries {row.characterName} past their Insanity Rating
									({row.insanityRating}) — permanent meltdown territory.
									Committing is allowed; the end is the GM's call.
								</p>
							{/if}

							<!-- Step 4 · Shock (CONTEXT: Shock; ADR-0030): this application
						     carries the ego across Lucidity — record the 1d6-hours roll.
						     Catatonic applies at commit; the disorder pick follows. -->
							{#if rowStatus.shockFires}
								{#if row.shockHoursRoll !== null}
									<p
										class="text-sm text-destructive"
										data-test={`stress-shock-recorded-${row.campaignCharacterId}`}
									>
										Shock! Crosses Lucidity ({row.lucidity}) — catatonic for
										{row.shockHoursRoll}
										hour{row.shockHoursRoll === 1 ? "" : "s"}
									</p>
								{:else if canSubmit}
									<div class="flex flex-wrap items-end gap-2">
										<span class="text-sm text-destructive">
											Shock! Crosses Lucidity ({row.lucidity}) — roll 1d6 hours
										</span>
										<RollInput
											id={`stress-shock-${row.campaignCharacterId}`}
											data-test={`stress-shock-roll-${row.campaignCharacterId}`}
											diceType="d6"
											bind:value={
												() => stressShockDrafts[draftKey],
												(value) => (stressShockDrafts[draftKey] = value)
											}
											onSubmit={() => {
											const rollDraft = stressShockDrafts[draftKey];
											if (rollDraft !== undefined)
												onSubmitStressShockHours(staged._id, row.campaignCharacterId, rollDraft);
										}}
										/>
										<DiceRollButton
											data-test={`dice-roll-stress-shock-${row.campaignCharacterId}`}
											dice={["d6"]}
											onRolled={([result]) => (stressShockDrafts[draftKey] = result.value)}
										/>
										<Button
											type="button"
											data-test={`submit-stress-shock-${row.campaignCharacterId}`}
											disabled={stressShockDrafts[draftKey] === undefined}
											onclick={() => {
											const rollDraft = stressShockDrafts[draftKey];
											if (rollDraft !== undefined)
												onSubmitStressShockHours(staged._id, row.campaignCharacterId, rollDraft);
										}}
										>
											Submit hours
										</Button>
									</div>
								{:else}
									<span
										class="text-muted-foreground text-sm"
										data-test="stress-waiting"
									>
										Waiting for {controllingPlayerName(rollParticipant)}
									</span>
								{/if}
							{/if}
						</div>
					{/each}
				</div>
				{#if isGm}
					<div class="flex flex-wrap gap-2">
						<Button
							type="button"
							variant="outline"
							data-test="stress-roll-npcs"
							disabled={rollingStressNpcs || pendingStressNpcs(rows, residual).length === 0}
							onclick={() => void autoRollStressNpcs(staged)}
						>
							<Dices />
							Roll NPCs
						</Button>
						<Button
							type="button"
							data-test="commit-stress-test"
							disabled={!allRowsResolved}
							onclick={() => onCommitStressTest(staged._id)}
						>
							Commit stress test
						</Button>
					</div>
				{/if}
			</div>
		{/if}

		{#if staged.kind === "disorder_gained"}
			{@const disorderName = (staged.payload.disorderName ?? null) as string | null}
			{@const warning = (staged.payload.recentGainWarning ?? null) as string | null}
			<div class={`${detailBox} grid gap-3`} data-test="pending-disorder-gain">
				<p class="font-semibold">
					{staged.payload.characterName}
					gains a disorder
					{#if staged.payload.shock === true}
						<span class="font-mono text-2xs text-muted-foreground"
							>(from Shock — pick one that fits the fiction)</span
						>
					{/if}
				</p>
				{#if warning}
					<!-- At most one disorder per month warns, never blocks (CONTEXT:
				     Shock; Compute-and-assist). -->
					<p
						class="rounded-sm border border-stress/40 bg-stress/10 p-2 text-sm text-stress"
						data-test="disorder-month-warning"
					>
						⚠ {warning}
					</p>
				{/if}
				{#if isGm}
					<Combobox
						id={`disorder-pick-${staged._id}`}
						options={disorderOptions}
						value={disorderName ?? ""}
						onValueChange={(value) => onPickShockDisorder(staged._id, value)}
						placeholder="Pick a disorder from the catalog"
						searchPlaceholder="Search disorders…"
						data-test="disorder-pick"
					/>
					<Button
						type="button"
						data-test="commit-disorder-gain"
						disabled={!disorderName}
						onclick={() => onCommitSimple(staged._id)}
					>
						Commit disorder
					</Button>
				{:else}
					<p class="text-muted-foreground text-sm">
						{disorderName ?? "The GM is choosing a disorder…"}
					</p>
				{/if}
			</div>
		{/if}
	</EventCardShell>
{/if}
