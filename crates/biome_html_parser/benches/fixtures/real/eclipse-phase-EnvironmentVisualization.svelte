<script lang="ts" module>
import type {
	AreaEffectProfile,
	EnvironmentGravity,
	ObjectHealth,
	RoomBoundary,
	SpatialVector,
} from "@eclipse-phase-gm-platform/eclipse-phase";
import type { EnvironmentGroupView } from "./groups";
import type { OccupantCondition } from "./scene-annotations";

export type EnvironmentRoomView = {
	_id: string;
	name: string;
	position: SpatialVector;
	dimensions: SpatialVector;
	/** Persistent group membership (issue 59); an editor-only concern. */
	groupId?: string | null;
};

export type EnvironmentObjectView = {
	_id: string;
	name: string;
	kind: "door" | "cover" | "item" | "generic";
	position: SpatialVector;
	dimensions: SpatialVector;
	cover: "none" | "minor" | "moderate" | "major";
	lineOfSight: "permits" | "obscures" | "blocks";
	passage: "permits" | "blocks";
	defaultOpen: boolean | null;
	open?: boolean | null;
	itemId?: string | null;
	boundaryReplacement?: boolean;
	boundaryAxis?: "x" | "y" | "z" | null;
	health?: ObjectHealth | null;
	damageState?: {
		damageTaken: number;
		woundsTaken: number;
		destroyed: boolean;
	} | null;
	controlDefinitionId?: string | null;
	controlLink?:
		| { status: "available"; meshTargetId: string; name: string }
		| { status: "unavailable"; reason: string }
		| null;
	boundaryPlacement: { warning: string | null } | null;
	groupId?: string | null;
	/** Import annotations (issue 47): names kept visible for re-linking. */
	itemNameAnnotation?: string | null;
	controlDefinitionNameAnnotation?: string | null;
};

export type EnvironmentOccupantView = {
	morphId: string;
	campaignCharacterId: string | null;
	name: string;
	kind: "character" | "shell";
	state?: "current" | "pending";
	environmentId: string | null;
	position: SpatialVector | null;
	dimensions: SpatialVector;
	/** Current damage/wounds shown on the in-scene label (issue 42). */
	condition?: OccupantCondition | null;
};

export type EnvironmentHazardView = {
	_id: string;
	name: string;
	position: SpatialVector;
	dimensions: SpatialVector;
	groupId?: string | null;
};

export type EnvironmentPortalView = {
	_id: string;
	name: string;
	position: SpatialVector;
	axis: "x" | "y" | "z";
	planarDimensions: { width: number; height: number };
	gateDoorId: string | null;
	gateOpen?: boolean;
	available?: boolean;
	groupId?: string | null;
	/** false = an unlinked half (issue 47): authoring structure only. */
	linked?: boolean;
	destination?: {
		environmentId: string;
		environmentName: string;
		position: SpatialVector;
		axis: "x" | "y" | "z";
		planarDimensions: { width: number; height: number };
	} | null;
};

export type EnvironmentView = {
	_id: string;
	name: string;
	gravity: EnvironmentGravity;
	rooms: EnvironmentRoomView[];
	objects?: EnvironmentObjectView[];
	hazards?: EnvironmentHazardView[];
	portals?: EnvironmentPortalView[];
	occupants?: EnvironmentOccupantView[];
	/** Persistent named groups (issue 59); absent outside the editor. */
	groups?: EnvironmentGroupView[];
	boundaries: RoomBoundary[];
};

/** Member ids handed to the create-group mutation (issue 59). */
export type EnvironmentGroupMembers = {
	roomIds: string[];
	objectIds: string[];
	hazardIds: string[];
	portalIds: string[];
	groupIds: string[];
};

/** Mutable per-endpoint state sent to the Portal endpoint update mutation. */
export type PortalEndpointUpdate = {
	name: string;
	position: SpatialVector;
	axis: "x" | "y" | "z";
	planarDimensions: { width: number; height: number };
	gateDoorId: string | null;
};

/** Full mutable object state sent to the authoring update mutation. */
export type EnvironmentObjectUpdate = {
	name: string;
	kind: "door" | "cover" | "item" | "generic";
	position: SpatialVector;
	dimensions: SpatialVector;
	cover: "none" | "minor" | "moderate" | "major";
	lineOfSight: "permits" | "obscures" | "blocks";
	passage: "permits" | "blocks";
	health: ObjectHealth | null;
	itemId: string | null;
	boundaryReplacement: boolean;
	boundaryAxis: "x" | "y" | "z" | null;
	defaultOpen: boolean | null;
	controlDefinitionId: string | null;
};
</script>

<script lang="ts">
import {
	boundaryPlacement,
	type SpatialSnapIncrement,
	snapSpatialValue,
	spatialVolumesOverlap,
	unionRoomBoundaries,
} from "@eclipse-phase-gm-platform/eclipse-phase";
import {
	Box,
	Boxes,
	Copy,
	Group,
	Magnet,
	Move3d,
	Pipette,
	Plus,
	Scaling,
	Trash2,
	Ungroup,
} from "@lucide/svelte";
import ConfirmRemoveDialog from "$lib/components/ConfirmRemoveDialog.svelte";
import { Button } from "$lib/components/ui/button";
import * as ButtonGroup from "$lib/components/ui/button-group";
import { Input } from "$lib/components/ui/input";
import { Label } from "$lib/components/ui/label";
import * as Select from "$lib/components/ui/select";
import * as Sheet from "$lib/components/ui/sheet";
import { IsCoarsePointer } from "$lib/hooks/is-coarse-pointer.svelte";
import { IsMobile } from "$lib/hooks/is-mobile.svelte";
import { prefersReducedMotion } from "$lib/motion";
import { cn } from "$lib/utils";
import EnvironmentCanvas from "./EnvironmentCanvas.svelte";
import type { TransitionRequest } from "./environment-transition";
import { formatDimensions, formatPosition, roomDisplayName } from "./format";
import GestureHint from "./GestureHint.svelte";
import {
	childGroups,
	clickTargetForRef,
	directMemberRefs,
	groupLeafRefs,
	nextGroupName,
	prunedEnteredStack,
} from "./groups";
import type { MovementPreview } from "./movement-preview";
import {
	applySelectionDelta,
	selectionBoundingVolume,
	selectionDragDelta,
	selectionIncludes,
	selectionRefKey,
	selectionSummary,
	toggleSelectionRef,
} from "./multi-select";
import type { ScenePing } from "./pings";
import {
	type PersistedCameraPose,
	resolveSelectionVolume,
	type SceneFrameRequest,
	type ScenePick,
	type SceneSelectionRef,
	type SceneVolume,
	sceneBoundingVolume,
	sceneLabels,
	scenePickForMode,
} from "./scene-annotations";
import {
	defaultPlacementVolume,
	WORK_PLANE_ORIENTATIONS,
	type WorkPlaneOrientation,
} from "./spatial-authoring";

function seatedDoorAxis(
	boundaries: RoomBoundary[],
	position: SpatialVector,
	dimensions: SpatialVector,
	fallback: "x" | "y" | "z",
) {
	for (const axis of ["x", "y", "z"] as const) {
		const placement = boundaryPlacement(boundaries, {
			id: "draft-door",
			name: "Draft Door",
			position,
			dimensions,
			boundaryReplacement: true,
			boundaryAxis: axis,
		});
		if (!placement.warning) return axis;
	}
	return fallback;
}

let {
	mode,
	environment,
	selectedRoomId = $bindable(null),
	selectedObjectId = $bindable(null),
	renderCanvas = true,
	areaPreview = null,
	movementPreview = null,
	cutoutSubjects = [],
	attackTarget = null,
	focusedCharacterId = null,
	playTransform = null,
	playTransformSlim = false,
	playDragVolume = null,
	onCameraPose = () => {},
	onPlayTransformChange = () => {},
	playPositionGestures = null,
	onPlayPositionGesture = () => {},
	onCreateRoom = () => {},
	onUpdateRoom = () => {},
	onRemoveRoom = () => {},
	onCreateObject = () => {},
	onUpdateObject = () => {},
	onSelectObject = () => {},
	onSelectTarget = () => {},
	onRemoveObject = () => {},
	onCreateHazard = () => {},
	controlDefinitions = [],
	campaignItems = [],
	portalDestinations = [],
	onCreatePortal = () => {},
	onUpdatePortalEndpoint = () => {},
	onRemovePortal = () => {},
	onActivatePortal = () => {},
	onSetObjectControl = () => {},
	onUpdateHazard = () => {},
	onRemoveHazard = () => {},
	onCreateGroup = () => {},
	onRenameGroup = () => {},
	onUngroup = () => {},
	onAssignToGroup = () => {},
	unlinkedPortals = [],
	onLinkPortal = () => {},
	onUnlinkPortal = () => {},
	overlayTopLeft,
	overlayTopRight,
	overlayBottom,
	inspectorPersistenceKey = null,
	pings = [],
	onPing = null,
}: {
	mode: "edit" | "play";
	environment: EnvironmentView;
	selectedRoomId?: string | null;
	selectedObjectId?: string | null;
	renderCanvas?: boolean;
	areaPreview?: {
		profile: AreaEffectProfile;
		origin: SpatialVector;
		direction: SpatialVector;
	} | null;
	movementPreview?: MovementPreview | null;
	cutoutSubjects?: SpatialVector[];
	/** The current attack target, highlighted distinctly from the selection. */
	attackTarget?: { kind: "character" | "object"; id: string } | null;
	/** Roster-focused identity, distinct from an armed pending attack target. */
	focusedCharacterId?: string | null;
	/** Live ping markers for the displayed Environment (CONTEXT.md "Ping"). */
	pings?: ScenePing[];
	/**
	 * Enables the ping gesture (play mode): Alt+click / touch long-press. The
	 * host passes null while an armed workflow owns spatial pointing.
	 */
	onPing?: ((point: SpatialVector) => void) | null;
	/**
	 * Play-mode transient position being picked — a pending movement
	 * destination, an Area-effect origin, or a planned-shell placement. The
	 * translate gizmo attaches to this volume so the controller drags the
	 * position instead of typing coordinates (ADR-0041). Dragging only
	 * previews — staging stays with the host.
	 */
	playTransform?: {
		position: SpatialVector;
		dimensions: SpatialVector;
	} | null;
	/** Compact arrows-only gizmo for the play transform (ADR-0041). */
	playTransformSlim?: boolean;
	/**
	 * Play-mode direct manipulation (ADR-0041): the pending-destination ghost
	 * is directly grabbable; drags report through onPlayTransformChange.
	 */
	playDragVolume?: {
		position: SpatialVector;
		dimensions: SpatialVector;
	} | null;
	/**
	 * Mirrors the persisted camera pose to the host so keyboard/pad nudges
	 * can be camera-relative (ADR-0041).
	 */
	onCameraPose?: (pose: PersistedCameraPose) => void;
	onPlayTransformChange?: (position: SpatialVector) => void;
	playPositionGestures?: {
		primary?: { dimensions: SpatialVector; pointer: "any" | "touch" };
		secondary?: { dimensions: SpatialVector };
	} | null;
	onPlayPositionGesture?: (gesture: {
		button: "primary" | "secondary";
		position: SpatialVector;
		pick: ScenePick | null;
	}) => void;
	/**
	 * Creation happens at an authored volume: the confirmed drag-to-draw draft
	 * or the default-size element Enter places at the cursor-plane origin.
	 */
	onCreateRoom?: (volume: {
		position: SpatialVector;
		dimensions: SpatialVector;
	}) => undefined | string | Promise<undefined | string>;
	onUpdateRoom?: (
		roomId: string,
		value: {
			name: string;
			position: SpatialVector;
			dimensions: SpatialVector;
		},
	) => void | Promise<void>;
	onRemoveRoom?: (roomId: string) => void | Promise<void>;
	onSelectObject?: (objectId: string) => void;
	onSelectTarget?: (target: {
		kind: "character" | "object";
		id: string;
	}) => void;
	controlDefinitions?: { _id: string; name: string; kind: string }[];
	campaignItems?: { _id: string; name: string }[];
	portalDestinations?: { _id: string; name: string }[];
	onCreatePortal?: (destinationEnvironmentId: string) => void | Promise<void>;
	onUpdatePortalEndpoint?: (
		portalId: string,
		value: PortalEndpointUpdate,
	) => void | Promise<void>;
	onRemovePortal?: (portalId: string) => void | Promise<void>;
	/**
	 * Play-mode activation of an in-world transition (canvas plane or panel
	 * row). The host decides what it means — local view switch, or the pending
	 * movement destination — and it never stages anything by itself.
	 */
	onActivatePortal?: (portalId: string) => void;
	onSetObjectControl?: (
		objectId: string,
		definitionId: string | null,
	) => void | Promise<void>;
	onCreateObject?: (
		kind: "door" | "cover" | "item" | "generic",
		options?: {
			itemId?: string;
			/** Authored placement (Cover drag-to-draw / Enter default). */
			volume?: { position: SpatialVector; dimensions: SpatialVector };
		},
	) => undefined | string | Promise<undefined | string>;
	onUpdateObject?: (
		objectId: string,
		value: EnvironmentObjectUpdate,
	) => void | Promise<void>;
	onRemoveObject?: (objectId: string) => void | Promise<void>;
	onCreateHazard?: (volume?: {
		position: SpatialVector;
		dimensions: SpatialVector;
	}) => undefined | string | Promise<undefined | string>;
	onUpdateHazard?: (
		hazardId: string,
		value: { name: string; position: SpatialVector; dimensions: SpatialVector },
	) => void | Promise<void>;
	onRemoveHazard?: (hazardId: string) => void | Promise<void>;
	/** Persistent group authoring (issue 59); editor mode only. */
	onCreateGroup?: (
		name: string,
		members: EnvironmentGroupMembers,
	) => undefined | string | Promise<undefined | string>;
	onRenameGroup?: (groupId: string, name: string) => void | Promise<void>;
	onUngroup?: (groupId: string) => void | Promise<void>;
	onAssignToGroup?: (
		member: { kind: SceneSelectionRef["kind"] | "group"; id: string },
		groupId: string | null,
	) => void | Promise<void>;
	/** Unlinked Portals elsewhere in the campaign, offered for linking. */
	unlinkedPortals?: Array<{
		_id: string;
		name: string;
		environmentName: string;
	}>;
	onLinkPortal?: (
		portalId: string,
		otherPortalId: string,
	) => void | Promise<void>;
	onUnlinkPortal?: (portalId: string) => void | Promise<void>;
	/** Controls rendered inside the canvas bounds, top-left (issue 34). */
	overlayTopLeft?: import("svelte").Snippet;
	/** Controls rendered inside the canvas bounds, top-right (issue 34). */
	overlayTopRight?: import("svelte").Snippet;
	/**
	 * Contextual play controls rendered inside the canvas bounds, anchored to
	 * the bottom edge (issue 33). The canvas region never reflows when these
	 * appear or change.
	 */
	overlayBottom?: import("svelte").Snippet;
	/**
	 * Identifies the viewer + session for the desktop play-mode inspector's
	 * collapsed/open persistence (issue 72) — localStorage, never Convex.
	 * Without a key the collapse toggle still works, it just doesn't survive
	 * a reload. Edit mode ignores this entirely: its aside is always open.
	 */
	inspectorPersistenceKey?: string | null;
} = $props();

const playGizmo = $derived.by(() => {
	if (mode !== "play" || !playTransform) return undefined;
	return playTransformSlim ? "translate-slim" : "translate";
});

// --- Environment transition orchestration (issue 41) ------------------------
// The canvas renders `displayedEnvironment`, which lags the `environment`
// prop across identity changes so the semantic timeline stays explicit: the
// outgoing Environment dissolves out fully before the viewed Environment
// swaps, and the destination fabricates in only after it has been framed and
// prewarmed. A newer destination request supersedes an in-flight one — the
// settle handler always swaps to the *latest* prop, so stale destinations
// never mount. Presentation-local only: nothing here stages events or
// touches session state.
const transitionsActive = $derived(mode === "play" && renderCanvas);
// svelte-ignore state_referenced_locally -- the initial snapshot; the swap
// effect below keeps it in sync from then on
let displayedEnvironment = $state.raw(environment);
let swapPhase = $state<"idle" | "exit" | "enter">("idle");
let transitionRequest = $state<TransitionRequest | null>(null);
let transitionSeq = 0;

function sendTransition(target: "visible" | "hidden") {
	transitionSeq += 1;
	transitionRequest = {
		seq: transitionSeq,
		target,
		animate: !prefersReducedMotion(),
	};
}

// Initial load plays the entrance too: content mounts fully dissolved (the
// scene's uniforms start hidden when transitions are enabled), the mount
// effect frames the camera, and this request fabricates the scene in.
let entranceRequested = false;
$effect(() => {
	if (!transitionsActive || entranceRequested) return;
	entranceRequested = true;
	swapPhase = "enter";
	sendTransition("visible");
});

$effect(() => {
	const incoming = environment;
	if (incoming._id === displayedEnvironment._id) {
		// Same Environment: content updates flow straight through while idle.
		// During a transition the displayed snapshot stays frozen (mid-flight
		// remounts would clobber the animated piece scales); the settle
		// handler re-syncs to the latest prop.
		if (swapPhase === "idle" || !transitionsActive) {
			displayedEnvironment = incoming;
		}
		return;
	}
	if (!transitionsActive) {
		displayedEnvironment = incoming;
		return;
	}
	if (swapPhase !== "exit") {
		swapPhase = "exit";
		sendTransition("hidden");
	}
});

function handleTransitionSettled(seq: number) {
	if (seq !== transitionSeq) return;
	if (swapPhase === "exit") {
		// Fully hidden: swap to the latest requested destination, reframe the
		// camera instantly while nothing is visible, then fabricate in.
		displayedEnvironment = environment;
		const volume = sceneBoundingVolume({
			rooms: environment.rooms,
			objects: environment.objects ?? [],
			hazards: environment.hazards ?? [],
			portals: environment.portals ?? [],
			occupants: environment.occupants ?? [],
		});
		if (volume) {
			frameSeq += 1;
			frameRequest = { seq: frameSeq, volume, animate: false };
			lastFrameLabel = `environment-swap@${volume.position.x},${volume.position.y},${volume.position.z}`;
		}
		swapPhase = "enter";
		sendTransition("visible");
		return;
	}
	swapPhase = "idle";
	if (environment._id === displayedEnvironment._id) {
		displayedEnvironment = environment;
	}
	// A destination change that arrived mid-entrance re-triggers the swap
	// effect (it reads swapPhase) and starts the next exit from here.
}

let selectedHazardId = $state<string | null>(null);
let hydratedHazardId = $state<string | null>(null);
let hazardDraftName = $state("");
let hazardDraftPosition = $state<SpatialVector>({ x: 0, y: 0, z: 0 });
let hazardDraftDimensions = $state<SpatialVector>({ x: 1, y: 1, z: 1 });
// --- Cursor plane, snap, and transform-tool state (edit mode) ---------------
let workPlane = $state<WorkPlaneOrientation>("xz");
// Each orientation remembers its last offset along its normal.
let planeOffsets = $state<Record<WorkPlaneOrientation, number>>({
	xy: 0,
	xz: 0,
	yz: 0,
});
// Which element the armed placement mode authors; null means disarmed. Rooms
// and Cover share the identical two-phase draw / Enter-default flow.
let placementKind = $state<"room" | "cover" | "door" | "hazard" | null>(null);
const placementArmed = $derived(placementKind !== null);
let placementPhase = $state<"footprint" | "extrude" | null>(null);
let placementCancelSeq = $state(0);
let eyedropperArmed = $state(false);
let snapIncrement = $state<SpatialSnapIncrement>(1);
// Shift held during a drag is a momentary fine snap for pointer users.
let shiftFine = $state(false);
const effectiveSnap = $derived<SpatialSnapIncrement>(
	shiftFine ? 0.1 : snapIncrement,
);
function cycleSnapIncrement() {
	if (snapIncrement === 1) {
		snapIncrement = 0.5;
	} else if (snapIncrement === 0.5) {
		snapIncrement = 0.1;
	} else {
		snapIncrement = 1;
	}
}

const planeOffset = $derived(planeOffsets[workPlane]);
let hydratedRoomId = $state<string | null>(null);
let draftName = $state("");
let draftPosition = $state<SpatialVector>({ x: 0, y: 0, z: 0 });
let draftDimensions = $state<SpatialVector>({ x: 1, y: 1, z: 1 });
let hydratedObjectId = $state<string | null>(null);
let objectDraftName = $state("");
let objectDraftPosition = $state<SpatialVector>({ x: 0, y: 0, z: 0 });
let objectDraftDimensions = $state<SpatialVector>({ x: 1, y: 1, z: 1 });
let objectDraftCover = $state<EnvironmentObjectView["cover"]>("none");
let objectDraftLineOfSight =
	$state<EnvironmentObjectView["lineOfSight"]>("permits");
let objectDraftPassage = $state<EnvironmentObjectView["passage"]>("permits");
let objectDraftBoundaryAxis = $state<"none" | "x" | "y" | "z">("none");
let objectDraftDefaultOpen = $state(false);
let objectDraftHealth = $state<ObjectHealth | null>(null);
let newItemObjectId = $state("");
let selectedPortalId = $state<string | null>(null);
let hydratedPortalId = $state<string | null>(null);
let portalDraftName = $state("");
let portalDraftPosition = $state<SpatialVector>({ x: 0, y: 0, z: 0 });
let portalDraftAxis = $state<"x" | "y" | "z">("x");
let portalDraftWidth = $state(2);
let portalDraftHeight = $state(2);
let portalDraftGateId = $state<string>("none");
let newPortalDestinationId = $state("");
let newLinkPortalId = $state("");
let inspectorSheetOpen = $state(false);
const inspectorIsMobile = new IsMobile(1024);
// Gesture-hint modality (issue 68): the same coarse-pointer signal the play
// view uses, resolved once here for the editor's draw-tool hint.
const coarsePointer = new IsCoarsePointer();
const inputModality = $derived<"touch" | "pointer">(
	coarsePointer.current ? "touch" : "pointer",
);
// --- Desktop play-mode inspector collapse (issue 72) -------------------------
// Viewer-local presentation state, exactly like the camera pose below: never
// synced to Convex. Edit mode's aside is always open and never consults this.
// Play mode defaults collapsed so the canvas keeps the reclaimed width; the
// viewer's choice persists in localStorage keyed by whatever the host passes
// as `inspectorPersistenceKey` (the session id). Without a key the toggle
// still works for the current mount, it just won't survive a reload.
function inspectorOpenStorageKey(key: string) {
	return `ep:environment-inspector-open:${key}`;
}
function loadInspectorOpen(key: string | null): boolean {
	if (!key) return false;
	try {
		if (typeof localStorage === "undefined") return false;
		return localStorage.getItem(inspectorOpenStorageKey(key)) === "open";
	} catch {
		return false;
	}
}
// svelte-ignore state_referenced_locally -- init-time hydration by design
let inspectorOpen = $state(loadInspectorOpen(inspectorPersistenceKey));
function setInspectorOpen(next: boolean) {
	inspectorOpen = next;
	if (!inspectorPersistenceKey) return;
	try {
		if (typeof localStorage === "undefined") return;
		localStorage.setItem(
			inspectorOpenStorageKey(inspectorPersistenceKey),
			next ? "open" : "collapsed",
		);
	} catch {
		// Storage full or unavailable: the view simply won't persist.
	}
}
// Edit mode's aside never collapses; play mode gates on the stored choice.
const desktopInspectorOpen = $derived(mode === "edit" || inspectorOpen);
// --- Multi-selection (issue 54) & persistent groups (issue 59) ---------------
// Two selection sources: elements selected directly (`looseRefs`) and groups
// selected as units (`selectedGroupIds`). The operational set `selectionRefs`
// flattens groups to their leaf elements — the gizmo, outlines, moves,
// duplicates, and deletes all act on leaves, so issue 54's machinery treats a
// group as just another bag. The four single-element ids above mirror the
// selection whenever it is exactly one loose element.
let looseRefs = $state<SceneSelectionRef[]>([]);
let selectedGroupIds = $state<string[]>([]);
// The group-descent stack (issue 59): entering a group (double-click) makes
// its children the click targets; Esc ascends one level before clearing.
let enteredGroupIds = $state<string[]>([]);
const groupViews = $derived(environment.groups ?? []);
const groupPools = $derived({
	rooms: environment.rooms,
	objects: environment.objects ?? [],
	hazards: environment.hazards ?? [],
	portals: environment.portals ?? [],
});
// The scene list splits by membership in edit mode: grouped elements render
// inside the tree, loose ones in the flat lists. Play mode ignores groups.
const ungroupedObjects = $derived(
	mode === "edit"
		? (environment.objects ?? []).filter((object) => !object.groupId)
		: (environment.objects ?? []),
);
const ungroupedHazards = $derived(
	mode === "edit"
		? (environment.hazards ?? []).filter((hazard) => !hazard.groupId)
		: (environment.hazards ?? []),
);
const ungroupedPortals = $derived(
	mode === "edit"
		? (environment.portals ?? []).filter((portal) => !portal.groupId)
		: (environment.portals ?? []),
);
const ungroupedRooms = $derived(
	mode === "edit"
		? environment.rooms.filter((room) => !room.groupId)
		: environment.rooms,
);
const selectionRefs = $derived.by<SceneSelectionRef[]>(() => {
	const refs = [...looseRefs];
	const seen = new Set(refs.map(selectionRefKey));
	for (const groupId of selectedGroupIds) {
		for (const ref of groupLeafRefs(groupId, groupViews, groupPools)) {
			const key = selectionRefKey(ref);
			if (seen.has(key)) continue;
			seen.add(key);
			refs.push(ref);
		}
	}
	return refs;
});
const multiSelected = $derived(
	mode === "edit" && (selectionRefs.length > 1 || selectedGroupIds.length > 0),
);
// Exactly one group selected as a unit (no loose extras): the inspector adds
// the group's own identity — name editing and Ungroup.
const soloSelectedGroup = $derived(
	mode === "edit" && selectedGroupIds.length === 1 && looseRefs.length === 0
		? (groupViews.find((group) => group._id === selectedGroupIds[0]) ?? null)
		: null,
);
let hydratedGroupId = $state<string | null>(null);
let groupDraftName = $state("");
$effect(() => {
	if (soloSelectedGroup?._id === hydratedGroupId) return;
	hydratedGroupId = soloSelectedGroup?._id ?? null;
	if (soloSelectedGroup) groupDraftName = soloSelectedGroup.name;
});
// Scene-list tree disclosure: groups render expanded until collapsed.
let collapsedGroups = $state<ReadonlySet<string>>(new Set());
function toggleGroupExpanded(groupId: string) {
	const next = new Set(collapsedGroups);
	if (next.has(groupId)) next.delete(groupId);
	else next.add(groupId);
	collapsedGroups = next;
}

/** Display name + kind caption for a tree element row. */
function refDisplay(ref: SceneSelectionRef): { name: string; kind: string } {
	if (ref.kind === "room") {
		const room = environment.rooms.find(
			(candidate) => candidate._id === ref.id,
		);
		return {
			name: room ? roomDisplayName(room.name) : "Room",
			kind: "Room",
		};
	}
	if (ref.kind === "object") {
		const object = (environment.objects ?? []).find(
			(candidate) => candidate._id === ref.id,
		);
		return { name: object?.name ?? "Object", kind: object?.kind ?? "object" };
	}
	if (ref.kind === "hazard") {
		return {
			name:
				(environment.hazards ?? []).find(
					(candidate) => candidate._id === ref.id,
				)?.name ?? "Hazard",
			kind: "Hazard",
		};
	}
	return {
		name:
			(environment.portals ?? []).find((candidate) => candidate._id === ref.id)
				?.name ?? "Portal",
		kind: "Portal",
	};
}
// A group drag captures each member's committed position once, then previews
// one shared snapped delta; only the drag end commits (N single updates).
let multiDragStart = $state<{
	center: SpatialVector;
	positions: Map<string, SpatialVector>;
} | null>(null);
let multiDragDelta = $state<SpatialVector | null>(null);
let duplicateNotice = $state<string | null>(null);
let frameRequest = $state<SceneFrameRequest | null>(null);
let transformMode = $state<"translate" | "resize">("translate");
let frameSeq = 0;
// --- Projection & camera pose persistence (issue 51) -------------------------
// The chosen projection and the settled camera pose persist per Environment
// so a reload restores the view. Hydrated synchronously at init so the scene
// mounts already in the stored projection.
function cameraPoseStorageKey(environmentId: string) {
	return `ep:environment-camera:${environmentId}`;
}
function loadStoredCameraPose(
	environmentId: string,
): PersistedCameraPose | null {
	try {
		if (typeof localStorage === "undefined") return null;
		const raw = localStorage.getItem(cameraPoseStorageKey(environmentId));
		if (!raw) return null;
		const pose = JSON.parse(raw) as PersistedCameraPose;
		if (pose.projection !== "perspective" && pose.projection !== "orthographic")
			return null;
		return pose;
	} catch {
		return null;
	}
}
// svelte-ignore state_referenced_locally -- init-time hydration by design
const initialCameraPose = loadStoredCameraPose(environment._id);
// The restored pose seeds the host's camera heading before the first orbit
// interaction reports one (camera-relative nudging, ADR-0041).
$effect(() => {
	if (initialCameraPose) onCameraPose(initialCameraPose);
});
let projection = $state<"perspective" | "orthographic">(
	initialCameraPose?.projection ?? "perspective",
);
function handleCameraPoseChange(pose: PersistedCameraPose) {
	onCameraPose(pose);
	try {
		if (typeof localStorage === "undefined") return;
		localStorage.setItem(
			cameraPoseStorageKey(environment._id),
			JSON.stringify(pose),
		);
	} catch {
		// Storage full or unavailable: the view simply won't persist.
	}
}
function setProjection(next: "perspective" | "orthographic") {
	if (projection === next) return;
	projection = next;
	// Persist the mode flip immediately: the scene reports a full pose right
	// after, but the no-WebGL surfaces have no scene to do it for them.
	const stored = loadStoredCameraPose(environment._id);
	handleCameraPoseChange(
		stored
			? { ...stored, projection: next }
			: {
					projection: next,
					position: { x: 13, y: 11, z: 13 },
					target: { x: 0, y: 0, z: 0 },
					zoom: 1,
				},
	);
}
// The harness (renderCanvas=false) exposes the last framing request so camera
// behavior stays testable without WebGL.
let lastFrameLabel = $state<string | null>(null);
let pendingFocus = $state<SceneSelectionRef | null>(null);
const selectedObject = $derived(
	(environment.objects ?? []).find(
		(object) => object._id === selectedObjectId,
	) ?? null,
);
const selectedHazard = $derived(
	(environment.hazards ?? []).find(
		(hazard) => hazard._id === selectedHazardId,
	) ?? null,
);
const selectedRoom = $derived(
	environment.rooms.find((room) => room._id === selectedRoomId) ?? null,
);
const selectedPortal = $derived(
	(environment.portals ?? []).find(
		(portal) => portal._id === selectedPortalId,
	) ?? null,
);
const environmentDoors = $derived(
	(environment.objects ?? []).filter((object) => object.kind === "door"),
);
const sceneSelection = $derived.by<SceneSelectionRef | null>(() => {
	if (selectedRoomId) return { kind: "room", id: selectedRoomId };
	if (selectedObjectId) return { kind: "object", id: selectedObjectId };
	if (selectedHazardId) return { kind: "hazard", id: selectedHazardId };
	if (selectedPortalId) return { kind: "portal", id: selectedPortalId };
	return null;
});
// A group drag shifts every selected element by the shared preview delta;
// nothing commits until the drag ends.
function multiDragOffset(
	kind: SceneSelectionRef["kind"],
	id: string,
): SpatialVector | null {
	if (mode !== "edit" || !multiDragDelta) return null;
	return selectionIncludes(selectionRefs, { kind, id }) ? multiDragDelta : null;
}

function shiftedPosition(
	position: SpatialVector,
	delta: SpatialVector,
): SpatialVector {
	return {
		x: position.x + delta.x,
		y: position.y + delta.y,
		z: position.z + delta.z,
	};
}

// Draft values substitute into the scene only once the hydration effect has
// filled them for the selected element. On the selection flush itself the
// drafts still hold the previous element's values; using them then would
// recompute the boundary union with wrong volumes for one frame, remounting
// every wall mesh (and, through material disposal, evicting + synchronously
// recompiling their shader program — a driver stall on every selection).
const sceneRooms = $derived(
	displayedEnvironment.rooms.map((room) => {
		if (
			mode === "edit" &&
			room._id === selectedRoomId &&
			room._id === hydratedRoomId
		) {
			return {
				...room,
				position: draftPosition,
				dimensions: draftDimensions,
			};
		}
		const delta = multiDragOffset("room", room._id);
		return delta
			? { ...room, position: shiftedPosition(room.position, delta) }
			: room;
	}),
);
const sceneObjects = $derived(
	(displayedEnvironment.objects ?? []).map((object) => {
		if (
			mode === "edit" &&
			object._id === selectedObjectId &&
			object._id === hydratedObjectId
		) {
			return {
				...object,
				position: objectDraftPosition,
				dimensions: objectDraftDimensions,
			};
		}
		const delta = multiDragOffset("object", object._id);
		return delta
			? { ...object, position: shiftedPosition(object.position, delta) }
			: object;
	}),
);
const sceneHazards = $derived(
	(displayedEnvironment.hazards ?? []).map((hazard) => {
		if (
			mode === "edit" &&
			hazard._id === selectedHazardId &&
			hazard._id === hydratedHazardId
		) {
			return {
				...hazard,
				position: hazardDraftPosition,
				dimensions: hazardDraftDimensions,
			};
		}
		const delta = multiDragOffset("hazard", hazard._id);
		return delta
			? { ...hazard, position: shiftedPosition(hazard.position, delta) }
			: hazard;
	}),
);
const scenePortals = $derived(
	(displayedEnvironment.portals ?? []).map((portal) => {
		let current = portal;
		if (
			mode === "edit" &&
			portal._id === selectedPortalId &&
			portal._id === hydratedPortalId
		) {
			current = {
				...portal,
				position: portalDraftPosition,
				planarDimensions: {
					width: portalDraftWidth,
					height: portalDraftHeight,
				},
			};
		} else {
			const delta = multiDragOffset("portal", portal._id);
			if (delta) {
				current = {
					...portal,
					position: shiftedPosition(portal.position, delta),
				};
			}
		}
		return { ...current, label: portalDestinationText(portal) };
	}),
);
const multiDragMovesRooms = $derived(
	multiDragDelta !== null && selectionRefs.some((ref) => ref.kind === "room"),
);
const sceneBoundaries = $derived.by(() => {
	if (mode !== "edit" || (!selectedRoomId && !multiDragMovesRooms))
		return displayedEnvironment.boundaries;
	// A draft can be transiently invalid while the user types into the numeric
	// inspector (an emptied dimension, an off-grid intermediate value); keep
	// showing the committed union rather than crashing the scene.
	try {
		return unionRoomBoundaries(
			sceneRooms.map((room) => ({
				id: room._id,
				name: room.name,
				position: room.position,
				dimensions: room.dimensions,
			})),
		);
	} catch {
		return displayedEnvironment.boundaries;
	}
});
const labels = $derived(
	sceneLabels({
		rooms: sceneRooms,
		occupants: displayedEnvironment.occupants ?? [],
	}),
);
const scenePools = $derived({
	rooms: sceneRooms,
	objects: sceneObjects,
	hazards: sceneHazards,
	portals: scenePortals,
});
const selectionVolume = $derived(
	resolveSelectionVolume(sceneSelection, scenePools),
);
// The multi-selection's bounding volume tracks the drag preview (scenePools
// already carry the delta), so the gizmo rides along with the moving bag.
const multiVolumes = $derived(
	multiSelected
		? selectionRefs
				.map((ref) => resolveSelectionVolume(ref, scenePools))
				.filter((volume): volume is SceneVolume => volume !== null)
		: [],
);
const multiBounds = $derived(
	multiSelected ? selectionBoundingVolume(multiVolumes) : null,
);
const transformVolume = $derived(multiSelected ? multiBounds : selectionVolume);
const transformAxes = $derived.by(() => {
	if (multiSelected) return { x: true, y: true, z: true };
	if (sceneSelection?.kind !== "portal" || !selectedPortal) {
		return { x: true, y: true, z: true };
	}
	return {
		x: selectedPortal.axis !== "x",
		y: selectedPortal.axis !== "y",
		z: selectedPortal.axis !== "z",
	};
});
const attackTargetVolume = $derived.by(() => {
	if (!attackTarget) return null;
	if (attackTarget.kind === "object") {
		const object = (displayedEnvironment.objects ?? []).find(
			(candidate) => candidate._id === attackTarget.id,
		);
		return object
			? { position: object.position, dimensions: object.dimensions }
			: null;
	}
	const occupant = (displayedEnvironment.occupants ?? []).find(
		(candidate) => candidate.campaignCharacterId === attackTarget.id,
	);
	return occupant?.position
		? { position: occupant.position, dimensions: occupant.dimensions }
		: null;
});

function requestFrame(
	volume: { position: SpatialVector; dimensions: SpatialVector },
	label: string,
) {
	frameSeq += 1;
	frameRequest = { seq: frameSeq, volume };
	lastFrameLabel = `${label}@${volume.position.x},${volume.position.y},${volume.position.z}`;
}

// Viewer-local occupant camera-focus target (issue 61). Occupants are not
// authorable Environment elements, so they never join the selection refs;
// the most recent occupant pick (canvas or occupant list) becomes the
// focus-selection target until an element selection supersedes it.
// Presentation-only: targeting, the acting character, and committed state
// are untouched by focusing.
let focusedOccupantMorphId = $state<string | null>(null);

/** True when the occupant is a live, physically placed volume — pending
 * movement ghosts and unplaced occupants are never camera targets. */
function occupantFocusable(occupant: EnvironmentOccupantView): boolean {
	return occupant.state !== "pending" && occupant.position !== null;
}

const focusedOccupant = $derived.by(() => {
	if (!focusedOccupantMorphId) return null;
	const occupant = (displayedEnvironment.occupants ?? []).find(
		(candidate) => candidate.morphId === focusedOccupantMorphId,
	);
	return occupant && occupantFocusable(occupant) ? occupant : null;
});

// Occupants intentionally stay outside the authorable scene-ref selection, but
// the currently selected/focused occupant still needs the shared in-world
// outline + pointer marker. Prefer an explicit canvas/list pick, then fall back
// to the roster-focused character supplied by the session host.
const selectedOccupantVolume = $derived.by<SceneVolume | null>(() => {
	const occupant =
		focusedOccupant ??
		(displayedEnvironment.occupants ?? []).find(
			(candidate) =>
				candidate.campaignCharacterId === focusedCharacterId &&
				occupantFocusable(candidate),
		);
	return occupant?.position
		? { position: occupant.position, dimensions: occupant.dimensions }
		: null;
});

function focusOccupant(morphId: string) {
	const occupant = (displayedEnvironment.occupants ?? []).find(
		(candidate) => candidate.morphId === morphId,
	);
	focusedOccupantMorphId =
		occupant && occupantFocusable(occupant) ? morphId : null;
}

function frameScene() {
	const volume = sceneBoundingVolume({
		...scenePools,
		occupants: displayedEnvironment.occupants ?? [],
	});
	if (volume) requestFrame(volume, "scene");
}

function focusSelection() {
	// The live occupant volume frames with the same request semantics and
	// padding as any other selection (issue 61).
	if (focusedOccupant?.position) {
		requestFrame(
			{
				position: focusedOccupant.position,
				dimensions: focusedOccupant.dimensions,
			},
			`occupant:${focusedOccupant.morphId}`,
		);
		return;
	}
	if (!sceneSelection || !selectionVolume) return;
	requestFrame(
		selectionVolume,
		`selection:${sceneSelection.kind}:${sceneSelection.id}`,
	);
}

$effect(() => {
	if (selectedRoom?._id === hydratedRoomId) return;
	hydratedRoomId = selectedRoom?._id ?? null;
	if (!selectedRoom) return;
	draftName = selectedRoom.name;
	draftPosition = { ...selectedRoom.position };
	draftDimensions = { ...selectedRoom.dimensions };
});

$effect(() => {
	if (selectedHazard?._id === hydratedHazardId) return;
	hydratedHazardId = selectedHazard?._id ?? null;
	if (!selectedHazard) return;
	hazardDraftName = selectedHazard.name;
	hazardDraftPosition = { ...selectedHazard.position };
	hazardDraftDimensions = { ...selectedHazard.dimensions };
});

$effect(() => {
	if (selectedPortal?._id === hydratedPortalId) return;
	hydratedPortalId = selectedPortal?._id ?? null;
	if (!selectedPortal) return;
	portalDraftName = selectedPortal.name;
	portalDraftPosition = { ...selectedPortal.position };
	portalDraftAxis = selectedPortal.axis;
	portalDraftWidth = selectedPortal.planarDimensions.width;
	portalDraftHeight = selectedPortal.planarDimensions.height;
	portalDraftGateId = selectedPortal.gateDoorId ?? "none";
});

$effect(() => {
	if (selectedObject?._id === hydratedObjectId) return;
	hydratedObjectId = selectedObject?._id ?? null;
	if (!selectedObject) return;
	objectDraftName = selectedObject.name;
	objectDraftPosition = { ...selectedObject.position };
	objectDraftDimensions = { ...selectedObject.dimensions };
	objectDraftCover = selectedObject.cover;
	objectDraftLineOfSight = selectedObject.lineOfSight;
	objectDraftPassage = selectedObject.passage;
	objectDraftBoundaryAxis = selectedObject.boundaryReplacement
		? (selectedObject.boundaryAxis ?? "none")
		: "none";
	objectDraftDefaultOpen = selectedObject.defaultOpen ?? false;
	objectDraftHealth = selectedObject.health
		? { ...selectedObject.health }
		: null;
});

// Every write path rounds through the shared float-exact snap helpers so the
// server-validated union face-equality holds (ADR-0040): centers on the
// 0.05 m half-resolution grid, spans on the 0.1 m resolution.
function snappedCenter(vector: SpatialVector): SpatialVector {
	return {
		x: exactOffset(vector.x),
		y: exactOffset(vector.y),
		z: exactOffset(vector.z),
	};
}

function snappedSpan(vector: SpatialVector): SpatialVector {
	return {
		x: Math.max(0.1, snapSpatialValue(vector.x)),
		y: Math.max(0.1, snapSpatialValue(vector.y)),
		z: Math.max(0.1, snapSpatialValue(vector.z)),
	};
}

// Autosave: each inspector edit commits on interaction completion (change
// event = blur/Enter/stepper commit), never per keystroke. A failed mutation
// leaves the draft untouched so the user can correct and recommit.
async function commitHazard() {
	if (!selectedHazard) return;
	hazardDraftPosition = snappedCenter(hazardDraftPosition);
	hazardDraftDimensions = snappedSpan(hazardDraftDimensions);
	await onUpdateHazard(selectedHazard._id, {
		name: hazardDraftName,
		position: { ...hazardDraftPosition },
		dimensions: { ...hazardDraftDimensions },
	});
}

async function commitRoom() {
	if (!selectedRoom) return;
	draftPosition = snappedCenter(draftPosition);
	draftDimensions = snappedSpan(draftDimensions);
	await onUpdateRoom(selectedRoom._id, {
		name: draftName,
		position: { ...draftPosition },
		dimensions: { ...draftDimensions },
	});
}

async function commitObject() {
	if (!selectedObject) return;
	const isDoor = selectedObject.kind === "door";
	objectDraftPosition = snappedCenter(objectDraftPosition);
	objectDraftDimensions = snappedSpan(objectDraftDimensions);
	await onUpdateObject(selectedObject._id, {
		name: objectDraftName,
		kind: selectedObject.kind,
		position: { ...objectDraftPosition },
		dimensions: { ...objectDraftDimensions },
		cover: objectDraftCover,
		lineOfSight: objectDraftLineOfSight,
		// A closed Door always blocks passage; the rules reject anything else.
		passage: isDoor ? "blocks" : objectDraftPassage,
		health: objectDraftHealth ? { ...objectDraftHealth } : null,
		itemId: selectedObject.itemId ?? null,
		boundaryReplacement: objectDraftBoundaryAxis !== "none",
		boundaryAxis:
			objectDraftBoundaryAxis === "none" ? null : objectDraftBoundaryAxis,
		defaultOpen: isDoor ? objectDraftDefaultOpen : null,
		controlDefinitionId: selectedObject.controlDefinitionId ?? null,
	});
}

async function setDoorFacing(axis: "x" | "y" | "z") {
	const previousAxis = objectDraftBoundaryAxis;
	if (previousAxis === axis) return;
	if (previousAxis !== "none") {
		objectDraftDimensions = {
			...objectDraftDimensions,
			[previousAxis]: objectDraftDimensions[axis],
			[axis]: objectDraftDimensions[previousAxis],
		};
	}
	objectDraftBoundaryAxis = axis;
	await commitObject();
}

function boundaryAxisLabel(axis: "none" | "x" | "y" | "z", isDoor: boolean) {
	if (axis === "none") return "No boundary replacement";
	return axis.toUpperCase() + (isDoor ? " wall" : " axis");
}

const DEFAULT_OBJECT_HEALTH: ObjectHealth = {
	energyArmor: 10,
	kineticArmor: 10,
	woundThreshold: 8,
	destructionRating: 40,
};

async function addObjectHealth() {
	objectDraftHealth = { ...DEFAULT_OBJECT_HEALTH };
	await commitObject();
}

async function removeObjectHealth() {
	objectDraftHealth = null;
	await commitObject();
}

async function commitPortal() {
	if (!selectedPortal) return;
	portalDraftPosition = snappedCenter(portalDraftPosition);
	portalDraftWidth = Math.max(0.1, snapSpatialValue(portalDraftWidth));
	portalDraftHeight = Math.max(0.1, snapSpatialValue(portalDraftHeight));
	await onUpdatePortalEndpoint(selectedPortal._id, {
		name: portalDraftName,
		position: { ...portalDraftPosition },
		axis: portalDraftAxis,
		planarDimensions: { width: portalDraftWidth, height: portalDraftHeight },
		gateDoorId: portalDraftGateId === "none" ? null : portalDraftGateId,
	});
}

function previewTransformPosition(position: SpatialVector) {
	switch (sceneSelection?.kind) {
		case "room":
			draftPosition = position;
			break;
		case "object":
			objectDraftPosition = position;
			break;
		case "hazard":
			hazardDraftPosition = position;
			break;
		case "portal":
			portalDraftPosition = position;
			break;
	}
}

function previewTransformDimensions(dimensions: SpatialVector) {
	switch (sceneSelection?.kind) {
		case "room":
			draftDimensions = dimensions;
			break;
		case "object":
			objectDraftDimensions = dimensions;
			break;
		case "hazard":
			hazardDraftDimensions = dimensions;
			break;
		case "portal":
			if (!selectedPortal) break;
			if (selectedPortal.axis === "x") {
				portalDraftWidth = dimensions.z;
				portalDraftHeight = dimensions.y;
			} else if (selectedPortal.axis === "y") {
				portalDraftWidth = dimensions.x;
				portalDraftHeight = dimensions.z;
			} else {
				portalDraftWidth = dimensions.x;
				portalDraftHeight = dimensions.y;
			}
			break;
	}
}

async function commitTransformPosition() {
	switch (sceneSelection?.kind) {
		case "room":
			await commitRoom();
			break;
		case "object": {
			if (
				selectedObject?.kind === "door" &&
				objectDraftBoundaryAxis !== "none"
			) {
				const axis = seatedDoorAxis(
					displayedEnvironment.boundaries,
					objectDraftPosition,
					objectDraftDimensions,
					objectDraftBoundaryAxis,
				);
				if (axis !== objectDraftBoundaryAxis) {
					await setDoorFacing(axis);
					break;
				}
			}
			await commitObject();
			break;
		}
		case "hazard":
			await commitHazard();
			break;
		case "portal":
			await commitPortal();
			break;
	}
}

// --- Transform routing -------------------------------------------------------
// Multi-selections translate only (group resize has no coherent meaning for a
// mixed bag — issue 54); play mode always drags the transient play transform.
const canvasTransformMode = $derived.by<"translate" | "resize">(() => {
	if (mode !== "edit" || multiSelected) return "translate";
	return transformMode;
});

function handleTransformPositionChange(position: SpatialVector) {
	if (mode !== "edit") {
		onPlayTransformChange(position);
		return;
	}
	if (multiSelected) previewMultiTransform(position);
	else previewTransformPosition(position);
}

function handleTransformEnd() {
	if (mode !== "edit") return;
	if (multiSelected) void commitMultiTransform();
	else void commitTransformPosition();
}

// --- Group operations (issue 54) --------------------------------------------

/** The full update payload an object view already carries, repositioned. */
function objectUpdateFromView(
	object: EnvironmentObjectView,
	position: SpatialVector,
	overrides: Partial<EnvironmentObjectUpdate> = {},
): EnvironmentObjectUpdate {
	const isDoor = object.kind === "door";
	return {
		name: object.name,
		kind: object.kind,
		position,
		dimensions: { ...object.dimensions },
		cover: object.cover,
		lineOfSight: object.lineOfSight,
		passage: isDoor ? "blocks" : object.passage,
		health: object.health ? { ...object.health } : null,
		itemId: object.itemId ?? null,
		boundaryReplacement: object.boundaryReplacement ?? false,
		boundaryAxis: object.boundaryAxis ?? null,
		defaultOpen: isDoor ? (object.defaultOpen ?? false) : null,
		controlDefinitionId: object.controlDefinitionId ?? null,
		...overrides,
	};
}

function findRoom(id: string) {
	return environment.rooms.find((room) => room._id === id) ?? null;
}
function findObject(id: string) {
	return (
		(environment.objects ?? []).find((object) => object._id === id) ?? null
	);
}
function findHazard(id: string) {
	return (
		(environment.hazards ?? []).find((hazard) => hazard._id === id) ?? null
	);
}
function findPortal(id: string) {
	return (
		(environment.portals ?? []).find((portal) => portal._id === id) ?? null
	);
}

function committedRefPosition(ref: SceneSelectionRef): SpatialVector | null {
	switch (ref.kind) {
		case "room":
			return findRoom(ref.id)?.position ?? null;
		case "object":
			return findObject(ref.id)?.position ?? null;
		case "hazard":
			return findHazard(ref.id)?.position ?? null;
		case "portal":
			return findPortal(ref.id)?.position ?? null;
	}
}

// The gizmo reports its own snapped position; the first report captures the
// committed baseline (bag center + member positions), later ones update the
// shared preview delta. Relative offsets are preserved exactly because every
// member gets the identical delta.
function previewMultiTransform(position: SpatialVector) {
	if (!multiDragStart) {
		const center = multiBounds?.position;
		if (!center) return;
		const positions = new Map<string, SpatialVector>();
		for (const ref of selectionRefs) {
			const committed = committedRefPosition(ref);
			if (committed) positions.set(selectionRefKey(ref), { ...committed });
		}
		multiDragStart = { center: { ...center }, positions };
	}
	multiDragDelta = selectionDragDelta(
		multiDragStart.center,
		position,
		effectiveSnap,
	);
}

async function commitMultiTransform() {
	const start = multiDragStart;
	const delta = multiDragDelta;
	const refs = [...selectionRefs];
	multiDragStart = null;
	multiDragDelta = null;
	if (!start || !delta) return;
	if (delta.x === 0 && delta.y === 0 && delta.z === 0) return;
	for (const ref of refs) {
		const base = start.positions.get(selectionRefKey(ref));
		if (!base) continue;
		const position = applySelectionDelta(base, delta);
		switch (ref.kind) {
			case "room": {
				const room = findRoom(ref.id);
				if (!room) break;
				await onUpdateRoom(ref.id, {
					name: room.name,
					position,
					dimensions: { ...room.dimensions },
				});
				break;
			}
			case "object": {
				const object = findObject(ref.id);
				if (!object) break;
				// A door dragged off its boundary by a group move degrades exactly
				// like an individual unseat: saveable, cuts no opening, warns.
				await onUpdateObject(ref.id, objectUpdateFromView(object, position));
				break;
			}
			case "hazard": {
				const hazard = findHazard(ref.id);
				if (!hazard) break;
				await onUpdateHazard(ref.id, {
					name: hazard.name,
					position,
					dimensions: { ...hazard.dimensions },
				});
				break;
			}
			case "portal": {
				const portal = findPortal(ref.id);
				if (!portal) break;
				await onUpdatePortalEndpoint(ref.id, {
					name: portal.name,
					position,
					axis: portal.axis,
					planarDimensions: { ...portal.planarDimensions },
					gateDoorId: portal.gateDoorId ?? null,
				});
				break;
			}
		}
	}
}

// Duplicate clones every member offset by one snap increment (immediately
// draggable into place) and moves the selection onto the clones. Portal
// endpoints are skipped with visible feedback: endpoints are paired, possibly
// across Environments, and silently cloning a remote endpoint is spooky.
// Selected persistent groups clone their subtree structure too (issue 59).
async function cloneElement(
	ref: SceneSelectionRef,
	nudge: number,
): Promise<SceneSelectionRef | null> {
	if (ref.kind === "room") {
		const room = findRoom(ref.id);
		if (!room) return null;
		const volume = {
			position: snappedCenter({
				x: room.position.x + nudge,
				y: room.position.y,
				z: room.position.z + nudge,
			}),
			dimensions: { ...room.dimensions },
		};
		const id = await onCreateRoom(volume);
		if (typeof id !== "string") return null;
		await onUpdateRoom(id, {
			// An unnamed Room duplicates unnamed; " copy" only suffixes real names.
			name: room.name.trim() ? `${room.name} copy` : "",
			position: volume.position,
			dimensions: volume.dimensions,
		});
		return { kind: "room", id };
	}
	if (ref.kind === "object") {
		const object = findObject(ref.id);
		if (!object) return null;
		const position = snappedCenter({
			x: object.position.x + nudge,
			y: object.position.y,
			z: object.position.z + nudge,
		});
		const id = await onCreateObject(object.kind, {
			itemId: object.itemId ?? undefined,
			volume: { position, dimensions: { ...object.dimensions } },
		});
		if (typeof id !== "string") return null;
		await onUpdateObject(
			id,
			objectUpdateFromView(object, position, {
				name: `${object.name} copy`,
			}),
		);
		return { kind: "object", id };
	}
	if (ref.kind === "hazard") {
		const hazard = findHazard(ref.id);
		if (!hazard) return null;
		const position = snappedCenter({
			x: hazard.position.x + nudge,
			y: hazard.position.y,
			z: hazard.position.z + nudge,
		});
		const id = await onCreateHazard({
			position,
			dimensions: { ...hazard.dimensions },
		});
		if (typeof id !== "string") return null;
		await onUpdateHazard(id, {
			name: `${hazard.name} copy`,
			position,
			dimensions: { ...hazard.dimensions },
		});
		return { kind: "hazard", id };
	}
	return null;
}

function membersFromRefs(
	refs: SceneSelectionRef[],
	groupIds: string[],
): EnvironmentGroupMembers {
	const members: EnvironmentGroupMembers = {
		roomIds: [],
		objectIds: [],
		hazardIds: [],
		portalIds: [],
		groupIds,
	};
	for (const ref of refs) {
		if (ref.kind === "room") members.roomIds.push(ref.id);
		else if (ref.kind === "object") members.objectIds.push(ref.id);
		else if (ref.kind === "hazard") members.hazardIds.push(ref.id);
		else members.portalIds.push(ref.id);
	}
	return members;
}

/** Bottom-up subtree clone: cloned leaves regroup under fresh group rows. */
async function cloneGroupSubtree(
	groupId: string,
	cloneMap: Map<string, SceneSelectionRef>,
): Promise<string | null> {
	const clonedSubgroups: string[] = [];
	for (const child of childGroups(groupId, groupViews)) {
		const cloned = await cloneGroupSubtree(child._id, cloneMap);
		if (cloned) clonedSubgroups.push(cloned);
	}
	const clonedMembers = directMemberRefs(groupId, groupPools)
		.map((ref) => cloneMap.get(selectionRefKey(ref)))
		.filter((ref): ref is SceneSelectionRef => Boolean(ref));
	if (clonedMembers.length === 0 && clonedSubgroups.length === 0) return null;
	const source = groupViews.find((group) => group._id === groupId);
	const id = await onCreateGroup(
		`${source?.name ?? "Group"} copy`,
		membersFromRefs(clonedMembers, clonedSubgroups),
	);
	return typeof id === "string" ? id : null;
}

async function duplicateSelection() {
	duplicateNotice = null;
	const refs = [...selectionRefs];
	const groupIds = [...selectedGroupIds];
	const cloneMap = new Map<string, SceneSelectionRef>();
	let skippedPortals = 0;
	const nudge = effectiveSnap;
	for (const ref of refs) {
		if (ref.kind === "portal") {
			skippedPortals += 1;
			continue;
		}
		const clone = await cloneElement(ref, nudge);
		if (clone) cloneMap.set(selectionRefKey(ref), clone);
	}
	const clonedGroupIds: string[] = [];
	for (const groupId of groupIds) {
		const cloned = await cloneGroupSubtree(groupId, cloneMap);
		if (cloned) clonedGroupIds.push(cloned);
	}
	if (skippedPortals > 0) {
		duplicateNotice = `Skipped ${skippedPortals} portal ${
			skippedPortals === 1 ? "endpoint" : "endpoints"
		} — transitions are paired and must be authored directly.`;
	}
	const looseClones = looseRefs
		.map((ref) => cloneMap.get(selectionRefKey(ref)))
		.filter((ref): ref is SceneSelectionRef => Boolean(ref));
	if (looseClones.length > 0 || clonedGroupIds.length > 0) {
		looseRefs = looseClones;
		selectedGroupIds = clonedGroupIds;
		syncSingleSelection();
	}
}

// --- Persistent group actions (issue 59) --------------------------------------
async function groupSelection() {
	if (mode !== "edit") return;
	if (looseRefs.length + selectedGroupIds.length < 1) return;
	const id = await onCreateGroup(
		nextGroupName(groupViews),
		membersFromRefs(looseRefs, [...selectedGroupIds]),
	);
	enteredGroupIds = [];
	if (typeof id === "string") selectGroups([id]);
}

async function ungroupSelection() {
	const group = soloSelectedGroup;
	if (!group) return;
	clearSelection();
	enteredGroupIds = enteredGroupIds.filter((id) => id !== group._id);
	await onUngroup(group._id);
}

async function commitGroupName() {
	if (!soloSelectedGroup) return;
	await onRenameGroup(soloSelectedGroup._id, groupDraftName);
}

// Scene-list drag reparenting: rows carry their ref, group rows and the tree
// root accept drops. The canvas has no reparent gesture (it cannot express
// "change parent without moving in space").
function treeDragStart(
	event: DragEvent,
	member: { kind: SceneSelectionRef["kind"] | "group"; id: string },
) {
	event.dataTransfer?.setData("application/json", JSON.stringify(member));
	if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
}

function treeDrop(event: DragEvent, groupId: string | null) {
	event.preventDefault();
	event.stopPropagation();
	const raw = event.dataTransfer?.getData("application/json");
	if (!raw) return;
	try {
		const member = JSON.parse(raw) as {
			kind: SceneSelectionRef["kind"] | "group";
			id: string;
		};
		if (member.kind === "group" && member.id === groupId) return;
		void onAssignToGroup(member, groupId);
	} catch {
		// Not a scene-list drag payload; ignore.
	}
}

async function deleteSelection() {
	const refs = [...selectionRefs];
	clearSelection();
	for (const ref of refs) {
		switch (ref.kind) {
			case "room":
				await onRemoveRoom(ref.id);
				break;
			case "object":
				await onRemoveObject(ref.id);
				break;
			case "hazard":
				await onRemoveHazard(ref.id);
				break;
			case "portal":
				await onRemovePortal(ref.id);
				break;
		}
	}
}

// --- Shared-field editing (homogeneous multi-selections) ---------------------
const homogeneousKind = $derived.by<SceneSelectionRef["kind"] | null>(() => {
	if (!multiSelected) return null;
	const kind = selectionRefs[0]?.kind ?? null;
	return kind && selectionRefs.every((ref) => ref.kind === kind) ? kind : null;
});

/** The members' common value, or null when they disagree ("mixed"). */
function sharedNumber(values: number[]): number | null {
	if (values.length === 0) return null;
	return values.every((value) => value === values[0]) ? values[0] : null;
}
function sharedString<T extends string>(values: T[]): T | null {
	if (values.length === 0) return null;
	return values.every((value) => value === values[0]) ? values[0] : null;
}

const selectedRooms = $derived(
	homogeneousKind === "room"
		? selectionRefs
				.map((ref) => findRoom(ref.id))
				.filter((room): room is EnvironmentRoomView => room !== null)
		: [],
);
const selectedObjects = $derived(
	homogeneousKind === "object"
		? selectionRefs
				.map((ref) => findObject(ref.id))
				.filter((object): object is EnvironmentObjectView => object !== null)
		: [],
);
const selectedHazards = $derived(
	homogeneousKind === "hazard"
		? selectionRefs
				.map((ref) => findHazard(ref.id))
				.filter((hazard): hazard is EnvironmentHazardView => hazard !== null)
		: [],
);

// A shared-field edit fans out through the same autosave path as single
// edits: N patches, each preserving the member's other fields. Names are
// never bulk-edited (a same-name bag is a footgun).
async function commitSharedVolumeAxis(
	target: "position" | "dimensions",
	axis: keyof SpatialVector,
	raw: number,
) {
	if (!Number.isFinite(raw)) return;
	if (homogeneousKind === "room") {
		for (const room of selectedRooms) {
			const value = {
				name: room.name,
				position: { ...room.position },
				dimensions: { ...room.dimensions },
			};
			value[target][axis] = raw;
			value.position = snappedCenter(value.position);
			value.dimensions = snappedSpan(value.dimensions);
			await onUpdateRoom(room._id, value);
		}
		return;
	}
	if (homogeneousKind === "hazard") {
		for (const hazard of selectedHazards) {
			const value = {
				name: hazard.name,
				position: { ...hazard.position },
				dimensions: { ...hazard.dimensions },
			};
			value[target][axis] = raw;
			value.position = snappedCenter(value.position);
			value.dimensions = snappedSpan(value.dimensions);
			await onUpdateHazard(hazard._id, value);
		}
		return;
	}
	if (homogeneousKind === "object") {
		for (const object of selectedObjects) {
			const position = { ...object.position };
			const dimensions = { ...object.dimensions };
			if (target === "position") position[axis] = raw;
			else dimensions[axis] = raw;
			await onUpdateObject(
				object._id,
				objectUpdateFromView(object, snappedCenter(position), {
					dimensions: snappedSpan(dimensions),
				}),
			);
		}
	}
}

async function commitSharedObjectField(
	field: "cover" | "lineOfSight" | "passage",
	value: string,
) {
	for (const object of selectedObjects) {
		await onUpdateObject(
			object._id,
			objectUpdateFromView(object, { ...object.position }, {
				[field]: value,
			} as Partial<EnvironmentObjectUpdate>),
		);
	}
}

const selectedPortals = $derived(
	homogeneousKind === "portal"
		? selectionRefs
				.map((ref) => findPortal(ref.id))
				.filter((portal): portal is EnvironmentPortalView => portal !== null)
		: [],
);

// The homogeneous bag's members for shared position/dimension editing (rooms,
// hazards, and objects share the same volume shape).
const homogeneousVolumeMembers = $derived.by<
	Array<{
		position: SpatialVector;
		dimensions: SpatialVector;
	}>
>(() => {
	if (homogeneousKind === "room") return selectedRooms;
	if (homogeneousKind === "hazard") return selectedHazards;
	if (homogeneousKind === "object") return selectedObjects;
	return [];
});

async function commitSharedPortalNumber(
	field: "x" | "y" | "z" | "width" | "height",
	raw: number,
) {
	if (!Number.isFinite(raw)) return;
	for (const portal of selectedPortals) {
		const position = { ...portal.position };
		const planarDimensions = { ...portal.planarDimensions };
		if (field === "width" || field === "height") {
			planarDimensions[field] = Math.max(0.1, snapSpatialValue(raw));
		} else {
			position[field] = raw;
		}
		await onUpdatePortalEndpoint(portal._id, {
			name: portal.name,
			position: snappedCenter(position),
			axis: portal.axis,
			planarDimensions,
			gateDoorId: portal.gateDoorId ?? null,
		});
	}
}

function portalGateText(portal: EnvironmentPortalView) {
	if (!portal.gateDoorId) return "";
	return portal.gateOpen ? " · Gate open" : " · Gate closed";
}

/** In-world caption for a transition; never names the Portal concept. */
function portalDestinationText(portal: EnvironmentPortalView) {
	return portal.destination
		? `To ${portal.destination.environmentName}`
		: "Destination unavailable";
}
// The selection state is the single source of truth (issue 54). The four
// single-element ids mirror it whenever exactly one loose element is
// selected, so every existing single-selection surface (draft hydration,
// inspectors, the parent's selectedRoomId binding) keeps working unchanged;
// anything else nulls them all and the multi/group inspector takes over.
function syncSingleSelection() {
	const only =
		looseRefs.length === 1 && selectedGroupIds.length === 0
			? looseRefs[0]
			: null;
	selectedRoomId = only?.kind === "room" ? only.id : null;
	selectedObjectId = only?.kind === "object" ? only.id : null;
	selectedHazardId = only?.kind === "hazard" ? only.id : null;
	selectedPortalId = only?.kind === "portal" ? only.id : null;
}

function applySelectionRefs(refs: SceneSelectionRef[]) {
	looseRefs = refs;
	selectedGroupIds = [];
	// An element selection (or a clear) supersedes the occupant focus target.
	focusedOccupantMorphId = null;
	syncSingleSelection();
}

function selectGroups(groupIds: string[]) {
	looseRefs = [];
	selectedGroupIds = groupIds;
	focusedOccupantMorphId = null;
	syncSingleSelection();
}

function toggleGroupSelection(groupId: string) {
	selectedGroupIds = selectedGroupIds.includes(groupId)
		? selectedGroupIds.filter((candidate) => candidate !== groupId)
		: [...selectedGroupIds, groupId];
	focusedOccupantMorphId = null;
	syncSingleSelection();
}

function selectRoom(roomId: string) {
	applySelectionRefs([{ kind: "room", id: roomId }]);
}

function selectObject(objectId: string) {
	applySelectionRefs([{ kind: "object", id: objectId }]);
	onSelectObject(objectId);
	onSelectTarget({ kind: "object", id: objectId });
}

function selectHazard(hazardId: string) {
	applySelectionRefs([{ kind: "hazard", id: hazardId }]);
}

function selectPortal(portalId: string) {
	applySelectionRefs([{ kind: "portal", id: portalId }]);
}

function selectElementRef(ref: SceneSelectionRef) {
	if (ref.kind === "room") selectRoom(ref.id);
	else if (ref.kind === "object") selectObject(ref.id);
	else if (ref.kind === "hazard") selectHazard(ref.id);
	else selectPortal(ref.id);
}

function clearSelection() {
	applySelectionRefs([]);
}

function toggleSelection(ref: SceneSelectionRef) {
	looseRefs = toggleSelectionRef(looseRefs, ref);
	focusedOccupantMorphId = null;
	syncSingleSelection();
}

// Marquee results union into the current selection: shift is the additive
// modifier everywhere, so the rectangle can only grow the set. Each swept
// element resolves to its click target at the current depth, so a marquee
// over grouped furniture picks up whole groups, not their innards.
function handleMarqueeSelect(refs: SceneSelectionRef[]) {
	const mergedLoose = [...looseRefs];
	const mergedGroups = [...selectedGroupIds];
	for (const ref of refs) {
		const target = clickTargetForRef(
			ref,
			groupPools,
			groupViews,
			enteredGroupIds,
		);
		if (target.kind === "group") {
			if (!mergedGroups.includes(target.id)) mergedGroups.push(target.id);
		} else if (!selectionIncludes(mergedLoose, target)) {
			mergedLoose.push(target);
		}
	}
	looseRefs = mergedLoose;
	selectedGroupIds = mergedGroups;
	syncSingleSelection();
}

// Deleted elements leave the selection on the next data flush, so a stale ref
// can never anchor the gizmo or the multi inspector. Only elements the data
// has *previously shown* prune this way: a just-duplicated clone is selected
// before its created row arrives from the backend, and it must stay selected
// through that gap rather than flash out of the set.
let knownElementIds: Record<
	SceneSelectionRef["kind"] | "group",
	Set<string>
> = {
	room: new Set(),
	object: new Set(),
	hazard: new Set(),
	portal: new Set(),
	group: new Set(),
};
$effect(() => {
	const pools = {
		room: new Set(environment.rooms.map((room) => room._id)),
		object: new Set((environment.objects ?? []).map((object) => object._id)),
		hazard: new Set((environment.hazards ?? []).map((hazard) => hazard._id)),
		portal: new Set((environment.portals ?? []).map((portal) => portal._id)),
		group: new Set(groupViews.map((group) => group._id)),
	};
	const known = knownElementIds;
	knownElementIds = pools;
	const survivingLoose = looseRefs.filter(
		(ref) => pools[ref.kind].has(ref.id) || !known[ref.kind].has(ref.id),
	);
	const survivingGroups = selectedGroupIds.filter(
		(groupId) => pools.group.has(groupId) || !known.group.has(groupId),
	);
	const survivingEntered = enteredGroupIds.filter((groupId) =>
		pools.group.has(groupId),
	);
	if (survivingEntered.length !== enteredGroupIds.length)
		enteredGroupIds = survivingEntered;
	if (
		survivingLoose.length !== looseRefs.length ||
		survivingGroups.length !== selectedGroupIds.length
	) {
		looseRefs = survivingLoose;
		selectedGroupIds = survivingGroups;
		syncSingleSelection();
	}
});

// Canvas clicks resolve to the same selection model as the DOM scene list, so
// the two stay in sync in both directions. Clicks only ever select — they
// never stage, confirm, or change the focused acting character. The one
// non-selection click is a play-mode transition: activating it is viewer-local
// navigation (or the pending movement destination), still never a staged event
// (ADR-0039). Shift-clicks (edit mode) toggle set membership instead of
// replacing; a shifted empty click keeps the selection (it is the stationary
// end of a would-be marquee, not a clear gesture). Grouped elements resolve
// to their outermost unentered group — the group acts as one unit — and a
// double-click descends one level (issue 59).
function handleScenePick(
	pick: ScenePick | null,
	modifiers?: { shift?: boolean; double?: boolean },
) {
	pick = scenePickForMode(pick, mode);
	const shift = mode === "edit" && Boolean(modifiers?.shift);
	if (!pick) {
		if (!shift) {
			clearSelection();
			enteredGroupIds = [];
		}
		return;
	}
	if (pick.kind === "occupant") {
		if (!shift) {
			// Targeting is unchanged; the pick additionally becomes the camera
			// focus-selection target (issue 61). Nothing stages or commits.
			if (pick.campaignCharacterId)
				onSelectTarget({ kind: "character", id: pick.campaignCharacterId });
			focusOccupant(pick.morphId);
		}
		return;
	}
	if (mode === "play") {
		if (pick.kind === "portal") onActivatePortal(pick.id);
		else if (pick.kind === "object") selectObject(pick.id);
		else if (pick.kind === "hazard") selectHazard(pick.id);
		return;
	}
	const ref: SceneSelectionRef = pick;
	if (shift) {
		const target = clickTargetForRef(
			ref,
			groupPools,
			groupViews,
			enteredGroupIds,
		);
		if (target.kind === "group") toggleGroupSelection(target.id);
		else toggleSelection(target);
		return;
	}
	if (modifiers?.double) {
		// The second click of a double: the first already selected the target
		// at the current depth; this one descends one level into it.
		const target = clickTargetForRef(
			ref,
			groupPools,
			groupViews,
			enteredGroupIds,
		);
		if (target.kind !== "group") return;
		enteredGroupIds = [...enteredGroupIds, target.id];
		const next = clickTargetForRef(
			ref,
			groupPools,
			groupViews,
			enteredGroupIds,
		);
		if (next.kind === "group") selectGroups([next.id]);
		else selectElementRef(next);
		return;
	}
	// A plain click outside the entered groups pops the stack back to the
	// deepest level that still shelters the clicked element.
	enteredGroupIds = prunedEnteredStack(
		ref,
		groupPools,
		groupViews,
		enteredGroupIds,
	);
	const target = clickTargetForRef(
		ref,
		groupPools,
		groupViews,
		enteredGroupIds,
	);
	if (target.kind === "group") selectGroups([target.id]);
	else selectElementRef(target);
}

function handleListSelect(
	ref: SceneSelectionRef,
	event: MouseEvent,
	activate: () => void,
) {
	if (mode === "edit" && event.shiftKey) {
		toggleSelection(ref);
		return;
	}
	activate();
}

// Creating an element selects it and brings it into view once the created
// row arrives from the backend.
$effect(() => {
	const focus = pendingFocus;
	if (!focus) return;
	const volume = resolveSelectionVolume(focus, scenePools);
	if (!volume) return;
	pendingFocus = null;
	if (focus.kind === "room") selectRoom(focus.id);
	else if (focus.kind === "object") selectObject(focus.id);
	else if (focus.kind === "hazard") selectHazard(focus.id);
	else if (focus.kind === "portal") selectPortal(focus.id);
	requestFrame(volume, `create:${focus.kind}:${focus.id}`);
});

async function createAndFocus(
	kind: SceneSelectionRef["kind"],
	create: () => undefined | string | Promise<undefined | string>,
) {
	const id = await create();
	if (typeof id === "string") pendingFocus = { kind, id };
}

function hazardsForOccupant(occupant: EnvironmentOccupantView) {
	if (!occupant.position) return [];
	return (environment.hazards ?? []).filter((hazard) =>
		spatialVolumesOverlap(
			{
				position: occupant.position as SpatialVector,
				dimensions: occupant.dimensions,
			},
			hazard,
		),
	);
}

/**
 * Occupant rows carry only what's unique to the spatial context (issue 72):
 * damage/wounds already ride the nameplate and the session roster, and a
 * live occupant's position already reads off its own nameplate — repeating
 * a raw coordinate tuple next to the kind is developer telemetry, not a
 * GM-scannable fact. What's actually unique here is placement/transition
 * status: a pending staged destination shows where it's staged to (nothing
 * else on screen says that yet), and an occupant with no volume at all is
 * flagged as unplaced.
 */
function occupantStatusLabel(occupant: EnvironmentOccupantView): string {
	const kind = occupant.kind === "character" ? "Character" : "Physical shell";
	if (occupant.state === "pending") {
		return occupant.position
			? `${kind} · Staged destination · ${formatPosition(occupant.position)}`
			: `${kind} · Staged destination`;
	}
	if (!occupant.position) return `${kind} · Not yet placed`;
	return kind;
}

// --- Cursor-plane placement (edit mode) --------------------------------------
function setTransformMode(tool: "translate" | "resize") {
	transformMode = tool;
	// A tool switch disarms the placement mode (and its draft with it).
	placementKind = null;
	eyedropperArmed = false;
}

// Clicking the armed kind's button disarms; clicking the other kind switches
// what the armed mode authors (abandoning any in-progress draft).
function toggleArmPlacement(kind: "room" | "cover" | "door" | "hazard") {
	if (placementKind !== null && placementKind !== kind) {
		placementCancelSeq += 1;
	}
	placementKind = placementKind === kind ? null : kind;
	eyedropperArmed = false;
	// Arming from the mobile Sheet closes it so the canvas is drawable.
	if (placementKind && inspectorIsMobile.current) inspectorSheetOpen = false;
}

function setWorkPlane(plane: WorkPlaneOrientation) {
	if (plane === workPlane) return;
	workPlane = plane;
	// An in-progress draft belongs to the previous plane; abandon it.
	if (placementPhase !== null) placementCancelSeq += 1;
}

/** Float-exact half-resolution rounding for plane offsets (ADR-0040). */
function exactOffset(value: number) {
	return Math.round(value * 20) / 20;
}

function commitPlaneOffset(value: number) {
	if (!Number.isFinite(value)) return;
	planeOffsets = {
		...planeOffsets,
		[workPlane]: snapSpatialValue(value, effectiveSnap),
	};
}

// Armed scroll moves the plane by the current snap increment, relative to
// wherever it sits (an eyedropper-picked half-resolution offset keeps its
// phase rather than jumping onto the absolute grid).
function stepPlaneOffset(direction: 1 | -1) {
	planeOffsets = {
		...planeOffsets,
		[workPlane]: exactOffset(
			planeOffsets[workPlane] + direction * effectiveSnap,
		),
	};
}

function setPlaneFromSurface(plane: WorkPlaneOrientation, offset: number) {
	workPlane = plane;
	planeOffsets = { ...planeOffsets, [plane]: exactOffset(offset) };
	eyedropperArmed = false;
}

// Enter's default sizes: Rooms are the settled 4×4 footprint × 3 deep;
// Cover keeps its long-standing 2 m cube.
const PLACEMENT_DEFAULT_SIZES: Record<
	"room" | "cover" | "door" | "hazard",
	{ inPlane: number; normal: number }
> = {
	room: { inPlane: 4, normal: 3 },
	cover: { inPlane: 2, normal: 2 },
	door: { inPlane: 2, normal: 1 },
	hazard: { inPlane: 2, normal: 2 },
};

// A successful placement disarms the tool (2026-07-11 follow-up direction):
// one arm, one element. Drawing another means clicking Add again.
function placeVolume(
	volume: { position: SpatialVector; dimensions: SpatialVector },
	isDefault = false,
) {
	const kind = placementKind;
	placementKind = null;
	if (kind === "cover" || kind === "door") {
		void createAndFocus("object", () =>
			onCreateObject(
				kind,
				isDefault && kind === "door" ? undefined : { volume },
			),
		);
		return;
	}
	if (kind === "hazard") {
		void createAndFocus("hazard", () => onCreateHazard(volume));
		return;
	}
	void createAndFocus("room", () => onCreateRoom(volume));
}

function isTypingTarget(target: EventTarget | null) {
	return (
		target instanceof HTMLElement &&
		(target.tagName === "INPUT" ||
			target.tagName === "TEXTAREA" ||
			target.isContentEditable)
	);
}

function handleWindowKeydown(event: KeyboardEvent) {
	if (event.key === "Shift") {
		shiftFine = true;
		return;
	}
	if (event.key === "Escape") {
		if (eyedropperArmed) {
			eyedropperArmed = false;
			return;
		}
		if (!placementArmed) {
			// Esc ascends one group level before clearing (issue 59), and clears
			// the selection when no tool is armed (issue 54).
			if (enteredGroupIds.length > 0) {
				const exited = enteredGroupIds.at(-1);
				enteredGroupIds = enteredGroupIds.slice(0, -1);
				if (exited) selectGroups([exited]);
				return;
			}
			if (selectionRefs.length > 0 || selectedGroupIds.length > 0)
				clearSelection();
			return;
		}
		// Mid-draft Escape abandons the draft but keeps drawing armed; a second
		// Escape leaves the mode.
		if (placementPhase !== null) placementCancelSeq += 1;
		else placementKind = null;
		return;
	}
	// Ctrl/Cmd+G groups the selection; +Shift ungroups the selected group
	// (issue 59).
	if (
		(event.key === "g" || event.key === "G") &&
		(event.ctrlKey || event.metaKey) &&
		!isTypingTarget(event.target)
	) {
		event.preventDefault();
		if (event.shiftKey) void ungroupSelection();
		else void groupSelection();
		return;
	}
	// Keyboard/no-WebGL creation: Enter places a default-size element at the
	// plane origin; preventDefault keeps a focused button from re-toggling.
	if (
		event.key === "Enter" &&
		placementKind !== null &&
		!isTypingTarget(event.target)
	) {
		event.preventDefault();
		const size = PLACEMENT_DEFAULT_SIZES[placementKind];
		placeVolume(
			defaultPlacementVolume(workPlane, planeOffset, size.inPlane, size.normal),
			true,
		);
	}
}

function handleWindowKeyup(event: KeyboardEvent) {
	if (event.key === "Shift") shiftFine = false;
}

$effect(() => {
	if (mode !== "edit") return;
	window.addEventListener("keydown", handleWindowKeydown);
	window.addEventListener("keyup", handleWindowKeyup);
	return () => {
		window.removeEventListener("keydown", handleWindowKeydown);
		window.removeEventListener("keyup", handleWindowKeyup);
	};
});
</script>

<section
	class={cn(
		"grid h-full min-h-0 gap-3 bg-background p-3",
		// A collapsed play-mode inspector hands the column back to the canvas
		// entirely (issue 72) — the gutter must vanish along with the aside,
		// not just leave it empty.
		!inspectorIsMobile.current &&
			desktopInspectorOpen &&
			"lg:grid-cols-[minmax(0,1fr)_19rem]",
	)}
	data-test="environment-visualization"
	data-mode={mode}
	data-inspector-open={!inspectorIsMobile.current ? desktopInspectorOpen : undefined}
	data-boundary-count={sceneBoundaries.length}
	data-placement-armed={mode === "edit" ? placementArmed : undefined}
	data-placement-kind={mode === "edit" ? placementKind : undefined}
	data-placement-phase={mode === "edit" ? placementPhase : undefined}
	data-work-plane={mode === "edit" ? workPlane : undefined}
	data-plane-offset={mode === "edit" ? planeOffset : undefined}
	data-snap-increment={mode === "edit" ? effectiveSnap : undefined}
	data-transition-phase={transitionsActive ? swapPhase : "idle"}
	data-displayed-environment={displayedEnvironment._id}
	data-selected-count={selectionRefs.length}
	data-selected-refs={selectionRefs.map(selectionRefKey).join(",")}
	data-selected-groups={selectedGroupIds.join(",")}
	data-entered-groups={enteredGroupIds.join(",")}
	data-projection={projection}
>
	<div class="relative min-h-80">
		{#if renderCanvas}
			<EnvironmentCanvas
				{mode}
				boundaries={sceneBoundaries}
				rooms={sceneRooms}
				objects={sceneObjects}
				hazards={sceneHazards}
				portals={scenePortals}
				occupants={displayedEnvironment.occupants ?? []}
				{areaPreview}
				{movementPreview}
				{cutoutSubjects}
				{selectedRoomId}
				showOrientationGizmo={mode === "edit"}
				transformMode={canvasTransformMode}
				transformSnap={mode === "edit" ? effectiveSnap : 0.1}
				transformPosition={mode === "edit" ? (transformVolume?.position ?? null) : (playTransform?.position ?? null)}
				transformDimensions={mode === "edit" ? (transformVolume?.dimensions ?? null) : (playTransform?.dimensions ?? null)}
				{transformAxes}
				transformSlim={mode === "play" && playTransformSlim}
				playDragVolume={mode === "play" ? playDragVolume : null}
				positionGestures={mode === "play" ? playPositionGestures : null}
				onPositionGesture={onPlayPositionGesture}
				placement={mode === "edit" ? { armed: placementArmed, plane: workPlane, offset: planeOffset } : null}
				eyedropperArmed={mode === "edit" && eyedropperArmed}
				{placementCancelSeq}
				selection={sceneSelection}
				selectionRefs={mode === "edit" ? selectionRefs : []}
				selectionIndicatorVolume={selectedOccupantVolume}
				marqueeEnabled={mode === "edit"}
				onMarqueeSelect={handleMarqueeSelect}
				targetVolume={attackTargetVolume}
				pings={mode === "play" ? pings : []}
				onPing={mode === "play" ? onPing : null}
				{focusedCharacterId}
				{focusedOccupantMorphId}
				attackTargetCharacterId={attackTarget?.kind === "character" ? attackTarget.id : null}
				{frameRequest}
				{projection}
				onProjectionChange={setProjection}
				{initialCameraPose}
				onCameraPoseChange={handleCameraPoseChange}
				onPickElement={handleScenePick}
				onTransformPositionChange={handleTransformPositionChange}
				onTransformDimensionsChange={mode === "edit" && !multiSelected ? previewTransformDimensions : () => {}}
				onTransformEnd={handleTransformEnd}
				onPlaneOffsetStep={stepPlaneOffset}
				onPlaneFromSurface={setPlaneFromSurface}
				onPlaceVolume={placeVolume}
				onPlacementPhaseChange={(phase) => (placementPhase = phase)}
				transitionsEnabled={transitionsActive}
				{transitionRequest}
				onTransitionSettled={handleTransitionSettled}
			/>
		{:else}
			<div
				class="grid h-full min-h-80 place-items-center rounded-sm border border-dashed bg-slate-950 text-slate-300"
				data-test="environment-scene-harness"
				data-selected-kind={sceneSelection?.kind}
				data-selected-id={sceneSelection?.id}
				data-selection-indicator={selectedOccupantVolume ? "occupant" : sceneSelection?.kind}
				data-target-kind={attackTargetVolume ? attackTarget?.kind : undefined}
				data-target-id={attackTargetVolume ? attackTarget?.id : undefined}
				data-play-gizmo={playGizmo}
				data-camera-request={lastFrameLabel}
			>
				<div class="grid gap-2 text-center">
					<p>
						{environment.boundaries.length}
						surviving boundary surfaces
					</p>
					<ul data-test="environment-scene-harness-labels">
						{#each labels as label (label.key)}
							<li
								data-test={`scene-label-${label.key}`}
								data-label-kind={label.kind}
								data-label-state={label.state}
								data-damage-taken={label.condition?.damageTaken}
								data-wounds-taken={label.condition?.woundsTaken}
							>
								{label.text}
							</li>
						{/each}
					</ul>
					{#if sceneSelection || selectedOccupantVolume}
						<p data-test="scene-selection-highlight">
							{#if sceneSelection}
								Highlighted {sceneSelection.kind}: {sceneSelection.id}
							{:else}
								Highlighted occupant
							{/if}
						</p>
					{/if}
					{#if mode === "play" && pings.length > 0}
						<ul data-test="environment-ping-markers">
							{#each pings as ping (ping.id)}
								<li
									data-test="environment-ping-marker"
									data-ping-id={ping.id}
									data-ping-color={ping.color}
									data-ping-username={ping.username}
									data-ping-x={ping.position.x}
									data-ping-y={ping.position.y}
									data-ping-z={ping.position.z}
								>
									{ping.username}
								</li>
							{/each}
						</ul>
					{/if}
				</div>
			</div>
		{/if}
		{#if mode === "edit"}
			<div
				class="pointer-events-auto absolute bottom-3 left-1/2 z-10 flex max-w-[calc(100%-1.5rem)] flex-wrap items-center justify-center gap-1 -translate-x-1/2 rounded-md border bg-background/95 p-1 shadow-md"
				role="toolbar"
				aria-label="Transform tools"
				data-test="environment-transform-toolbar"
			>
				<Button
					variant={transformMode === "translate" ? "secondary" : "ghost"}
					size="sm"
					aria-pressed={transformMode === "translate"}
					data-test="environment-tool-translate"
					onclick={() => setTransformMode("translate")}
				>
					<Move3d />
					Translate
				</Button>
				<Button
					variant={transformMode === "resize" ? "secondary" : "ghost"}
					size="sm"
					aria-pressed={transformMode === "resize"}
					data-test="environment-tool-resize"
					onclick={() => setTransformMode("resize")}
				>
					<Scaling />
					Resize
				</Button>
				<Button
					variant="ghost"
					size="sm"
					aria-pressed={snapIncrement !== 1}
					aria-label={`Snap increment ${snapIncrement} meter`}
					data-test="environment-snap-toggle"
					onclick={cycleSnapIncrement}
				>
					<Magnet />
					{snapIncrement}
					m
				</Button>
				<!-- Cursor-plane controls: canvas-interaction state lives with the
				     transform tools, not the inspector (issues 34/35 direction). -->
				<span
					class="mx-1 h-5 w-px shrink-0 bg-border"
					aria-hidden="true"
				></span>
				{#each WORK_PLANE_ORIENTATIONS as plane (plane)}
					<Button
						variant={workPlane === plane ? "secondary" : "ghost"}
						size="sm"
						aria-pressed={workPlane === plane}
						data-test={`environment-plane-${plane}`}
						onclick={() => setWorkPlane(plane)}
					>
						{plane.toUpperCase()}
					</Button>
				{/each}
				<Input
					type="number"
					class="h-8 w-20"
					step={effectiveSnap}
					aria-label="Cursor plane offset (m)"
					data-test="environment-plane-offset"
					value={planeOffset}
					onchange={(event) =>
						commitPlaneOffset(event.currentTarget.valueAsNumber)}
				/>
				<Button
					variant={eyedropperArmed ? "secondary" : "ghost"}
					size="sm"
					aria-pressed={eyedropperArmed}
					aria-label="Set plane from surface (Alt+click)"
					title="Set plane from surface (Alt+click)"
					data-test="environment-plane-eyedropper"
					onclick={() => (eyedropperArmed = !eyedropperArmed)}
				>
					<Pipette />
				</Button>
			</div>
		{/if}
		<!-- Overlay controls live inside the canvas bounds. The row itself passes
		     pointer events through so orbit drags on empty canvas keep working;
		     only the controls themselves are interactive, on panel backing so
		     they stay legible over any scene content. The row wraps in narrow
		     panes: without it the right cluster paints over (and blocks) the
		     left cluster's controls. -->
		<div
			class="pointer-events-none absolute inset-x-3 top-3 flex flex-wrap items-start justify-between gap-2"
			data-test="environment-canvas-overlay"
		>
			<div class="min-w-0">
				{#if overlayTopLeft}
					<div class="pointer-events-auto" data-test="environment-overlay-left">
						{@render overlayTopLeft()}
					</div>
				{:else}
					<p
						class="rounded-sm bg-background/90 px-2 py-1 font-mono text-xs uppercase"
					>
						{environment.name}
						· {environment.gravity}
					</p>
				{/if}
			</div>
			<div class="flex flex-col items-end gap-2">
				{#if overlayTopRight}
					<div
						class="pointer-events-auto"
						data-test="environment-overlay-right"
					>
						{@render overlayTopRight()}
					</div>
				{/if}
				<!-- Camera controls (issue 70): a bordered toolbar chrome — distinct
				     from the attachment panel's flat `bg-background/90` above — so
				     the two control families read as separate groups without adding
				     another stacked row. -->
				<div
					class="pointer-events-auto flex flex-wrap items-center gap-2 rounded-md border bg-background/95 p-1 shadow-md"
					role="toolbar"
					aria-label="Camera controls"
					data-test="environment-camera-controls"
				>
					<!-- Projection segmented control (issue 70): the selected segment
					     IS the current projection, never an ambiguous switch-to-X
					     label. Both segments read straight off `projection` (never a
					     separate local toggle), so the control stays in sync when the
					     orientation-gizmo axis presets force orthographic, or orbit
					     rotation reverts to perspective (issue 51). -->
					<ButtonGroup.Root data-test="environment-projection-toggle">
						<Button
							type="button"
							variant={projection === "perspective" ? "secondary" : "ghost"}
							size="sm"
							aria-pressed={projection === "perspective"}
							aria-label="Perspective projection"
							data-test="environment-projection-perspective"
							onclick={() => setProjection("perspective")}
						>
							Persp
						</Button>
						<Button
							type="button"
							variant={projection === "orthographic" ? "secondary" : "ghost"}
							size="sm"
							aria-pressed={projection === "orthographic"}
							aria-label="Orthographic projection"
							data-test="environment-projection-orthographic"
							onclick={() => setProjection("orthographic")}
						>
							Ortho
						</Button>
					</ButtonGroup.Root>
					<Button
						variant="ghost"
						size="sm"
						data-test="environment-frame-scene"
						onclick={frameScene}
					>
						Frame scene
					</Button>
					<Button
						variant="ghost"
						size="sm"
						disabled={!sceneSelection && !focusedOccupant}
						data-test="environment-focus-selection"
						onclick={focusSelection}
					>
						Focus selection
					</Button>
					{#if !sceneSelection && !focusedOccupant}
						<!-- The disabled reason must be readable without hover (issue
						     68's pattern, carried to issue 70): duplicated as visible
						     text since `aria-label`/`title` never surface on touch and
						     are unreliable on a disabled control. -->
						<span
							class="min-w-0 max-w-full basis-full text-xs text-muted-foreground"
							data-test="environment-focus-selection-reason"
						>
							Select an element or focus an occupant to enable.
						</span>
					{/if}
				</div>
			</div>
		</div>
		<!-- Bottom overlay: contextual play controls (issue 33) plus the mobile
		     inspector trigger stacked above them. Anchored inside the canvas so
		     appearing/disappearing controls never reflow the scene. -->
		<div
			class="pointer-events-none absolute inset-x-3 bottom-3 z-10 flex flex-col items-end gap-2"
		>
			{#if inspectorIsMobile.current}
				<Button
					class="pointer-events-auto bg-background/90"
					variant="outline"
					size="sm"
					data-test="environment-inspector-trigger"
					onclick={() => (inspectorSheetOpen = true)}
				>
					Inspector
				</Button>
			{:else if mode === "play"}
				<!-- Desktop play-mode collapse affordance (issue 72): defaults
				     collapsed so the canvas keeps the reclaimed width; the choice
				     persists per viewer/session in localStorage. -->
				<Button
					class="pointer-events-auto bg-background/90"
					variant="outline"
					size="sm"
					aria-pressed={inspectorOpen}
					data-test="environment-inspector-toggle"
					onclick={() => setInspectorOpen(!inspectorOpen)}
				>
					{inspectorOpen ? "Hide Inspector" : "Show Inspector"}
				</Button>
			{/if}
			{#if overlayBottom}
				<div
					class="pointer-events-auto w-full min-w-0"
					data-test="environment-overlay-bottom"
				>
					{@render overlayBottom()}
				</div>
			{/if}
		</div>
	</div>

	{#if !inspectorIsMobile.current && desktopInspectorOpen}
		<aside
			class="grid min-h-0 content-start gap-4 overflow-y-auto overflow-x-hidden rounded-sm border bg-card p-4"
			data-test="environment-inspector"
		>
			{@render inspectorPanel()}
		</aside>
	{/if}
</section>

<!-- The inspector content renders exactly once: in the desktop aside, or in a
     bottom Sheet at small widths (issue 32). -->

{#snippet inspectorPanel()}
	{#if mode === "edit"}
		<div class="grid gap-2" data-test="environment-edit-tools">
			<!-- Arms the cursor-plane placement mode: drag on the plane draws the
			     footprint, the gesture extrudes, a click confirms. Enter places a
			     default-size element at the plane origin (keyboard/no-WebGL path).
			     A successful placement disarms; Escape and tool switches disarm
			     too. Rooms and Cover share the identical flow. -->
			<Button
				variant={placementKind === "room" ? "secondary" : "default"}
				aria-pressed={placementKind === "room"}
				data-test="environment-add-room"
				onclick={() => toggleArmPlacement("room")}
			>
				<Plus />
				{placementKind === "room" ? "Drawing Room… (Esc to stop)" : "Add Room"}
			</Button>
			{#if placementArmed}
				<GestureHint
					modality={inputModality}
					pointer="Drag to draw the footprint, then move and click to set height · Alt+click eyedrops the work plane · Enter places a default size · Escape clears the draft, Escape again stops drawing"
					touch="Drag to draw the footprint, then drag again to set height · tap the tool button again to stop drawing"
				/>
			{/if}
			<div class="grid grid-cols-2 gap-2">
				<Button
					variant={placementKind === "door" ? "secondary" : "outline"}
					aria-pressed={placementKind === "door"}
					data-test="environment-add-door"
					onclick={() => toggleArmPlacement("door")}
					>{placementKind === "door" ? "Drawing Door…" : "Add Door"}</Button
				>
				<Button
					variant={placementKind === "cover" ? "secondary" : "outline"}
					aria-pressed={placementKind === "cover"}
					data-test="environment-add-cover"
					onclick={() => toggleArmPlacement("cover")}
					>{placementKind === "cover" ? "Drawing Cover…" : "Add Cover"}</Button
				>
				<Button
					variant="outline"
					data-test="environment-add-object"
					onclick={() => void createAndFocus("object", () => onCreateObject("generic"))}
					>Add Object</Button
				>
				<Button
					variant={placementKind === "hazard" ? "secondary" : "outline"}
					aria-pressed={placementKind === "hazard"}
					data-test="environment-add-hazard"
					onclick={() => toggleArmPlacement("hazard")}
					>{placementKind === "hazard" ? "Drawing Hazard…" : "Add Hazard"}</Button
				>
				{#if portalDestinations.length > 0}
					<Select.Root
						type="single"
						value={newPortalDestinationId}
						onValueChange={(value) => (newPortalDestinationId = value)}
					>
						<Select.Trigger
							class="w-full"
							aria-label="Portal destination"
							data-test="environment-portal-destination"
							>{portalDestinations.find((destination) => destination._id === newPortalDestinationId)?.name ?? "Select destination"}</Select.Trigger
						>
						<Select.Content>
							{#each portalDestinations as destination}
								<Select.Item value={destination._id} label={destination.name}
									>{destination.name}</Select.Item
								>
							{/each}
						</Select.Content>
					</Select.Root>
					<Button
						variant="outline"
						disabled={!newPortalDestinationId}
						data-test="environment-add-portal"
						onclick={() => void onCreatePortal(newPortalDestinationId)}
						>Add Portal</Button
					>
				{/if}
				{#if campaignItems.length > 0}
					<Select.Root
						type="single"
						value={newItemObjectId}
						onValueChange={(value) => (newItemObjectId = value)}
					>
						<Select.Trigger
							class="w-full"
							aria-label="Item instance"
							data-test="environment-item-select"
							>{campaignItems.find((item) => item._id === newItemObjectId)?.name ?? "Select Item"}</Select.Trigger
						>
						<Select.Content>
							{#each campaignItems as item}
								<Select.Item value={item._id} label={item.name}
									>{item.name}</Select.Item
								>
							{/each}
						</Select.Content>
					</Select.Root>
					<Button
						variant="outline"
						disabled={!newItemObjectId}
						data-test="environment-add-item-object"
						onclick={() => void createAndFocus("object", () => onCreateObject("item", { itemId: newItemObjectId }))}
						>Add Item object</Button
					>
				{/if}
				{#snippet groupTreeElementRow(ref: SceneSelectionRef)}
					{@const display = refDisplay(ref)}
					<li>
						<Button
							class="w-full justify-start"
							variant={selectionIncludes(looseRefs, ref) ? "secondary" : "ghost"}
							data-test={`environment-${ref.kind === "object" ? "object" : ref.kind}-${ref.id}`}
							draggable="true"
							ondragstart={(event: DragEvent) => treeDragStart(event, ref)}
							onclick={(event: MouseEvent) => handleListSelect(ref, event, () => selectElementRef(ref))}
							><Box /> {display.name} · {display.kind}</Button
						>
					</li>
				{/snippet}
				{#snippet groupTreeNode(groupId: string)}
					{@const group = groupViews.find((candidate) => candidate._id === groupId)}
					{@const expanded = !collapsedGroups.has(groupId)}
					{#if group}
						<li>
							<div
								class="flex items-center gap-1"
								role="presentation"
								ondragover={(event) => event.preventDefault()}
								ondrop={(event) => treeDrop(event, groupId)}
							>
								<Button
									variant="ghost"
									size="sm"
									class="w-7 shrink-0 px-0"
									aria-label={expanded ? "Collapse group" : "Expand group"}
									aria-expanded={expanded}
									data-test={`environment-group-toggle-${groupId}`}
									onclick={() => toggleGroupExpanded(groupId)}
									>{expanded ? "▾" : "▸"}</Button
								>
								<Button
									class="min-w-0 flex-1 justify-start"
									variant={selectedGroupIds.includes(groupId) ? "secondary" : "ghost"}
									data-test={`environment-group-row-${groupId}`}
									draggable="true"
									ondragstart={(event: DragEvent) => treeDragStart(event, { kind: "group", id: groupId })}
									onclick={(event: MouseEvent) => {
										if (event.shiftKey) toggleGroupSelection(groupId);
										else selectGroups([groupId]);
									}}
									><Boxes /> <span class="truncate">{group.name}</span></Button
								>
							</div>
							{#if expanded}
								<ul class="ml-6 grid gap-1">
									{#each childGroups(groupId, groupViews) as child (child._id)}
										{@render groupTreeNode(child._id)}
									{/each}
									{#each directMemberRefs(groupId, groupPools) as ref (selectionRefKey(ref))}
										{@render groupTreeElementRow(ref)}
									{/each}
								</ul>
							{/if}
						</li>
					{/if}
				{/snippet}
				{#if groupViews.length > 0}
					<!-- The persistent-group tree (issue 59): grouped elements live
					     here; loose elements stay in the flat lists below. Dropping a
					     row on a group row joins it; dropping on the tree header pops
					     it to root. -->
					<div class="grid gap-1" data-test="environment-group-tree">
						<p
							class="rounded-sm border border-dashed px-2 py-1 text-xs font-medium uppercase tracking-label text-muted-foreground"
							role="presentation"
							data-test="environment-group-tree-root"
							ondragover={(event) => event.preventDefault()}
							ondrop={(event) => treeDrop(event, null)}
						>
							Groups · drop here for root
						</p>
						<ul class="grid gap-1">
							{#each childGroups(null, groupViews) as rootGroup (rootGroup._id)}
								{@render groupTreeNode(rootGroup._id)}
							{/each}
						</ul>
					</div>
				{/if}
				{#if ungroupedObjects.length > 0}
					<ul class="grid gap-1" data-test="environment-object-list">
						{#each ungroupedObjects as object}
							<li>
								<Button
									class="w-full justify-start"
									variant={selectionIncludes(selectionRefs, { kind: "object", id: object._id }) ? "secondary" : "ghost"}
									data-test={`environment-object-${object._id}`}
									draggable="true"
									ondragstart={(event: DragEvent) => treeDragStart(event, { kind: "object", id: object._id })}
									onclick={(event) => handleListSelect({ kind: "object", id: object._id }, event, () => selectObject(object._id))}
									><Box /> {object.name} · {object.kind}</Button
								>
								{#if object.boundaryPlacement?.warning}
									<p
										class="px-2 text-xs text-amber-600"
										data-test={`environment-warning-${object._id}`}
									>
										{object.boundaryPlacement.warning}
									</p>
								{/if}
							</li>
						{/each}
					</ul>
				{/if}
				{#if ungroupedHazards.length > 0}
					<ul class="grid gap-1" data-test="environment-hazard-list">
						{#each ungroupedHazards as hazard}
							<li>
								<Button
									class="w-full justify-start"
									variant={selectionIncludes(selectionRefs, { kind: "hazard", id: hazard._id }) ? "secondary" : "ghost"}
									data-test={`environment-hazard-${hazard._id}`}
									draggable="true"
									ondragstart={(event: DragEvent) => treeDragStart(event, { kind: "hazard", id: hazard._id })}
									onclick={(event) => handleListSelect({ kind: "hazard", id: hazard._id }, event, () => selectHazard(hazard._id))}
									><Box /> {hazard.name} · Hazard</Button
								>
							</li>
						{/each}
					</ul>
				{/if}
				{#if ungroupedPortals.length > 0}
					<ul class="grid gap-1" data-test="environment-portal-scene-list">
						{#each ungroupedPortals as portal}
							<li>
								<Button
									class="w-full justify-start"
									variant={selectionIncludes(selectionRefs, { kind: "portal", id: portal._id }) ? "secondary" : "ghost"}
									data-test={`environment-portal-${portal._id}`}
									draggable="true"
									ondragstart={(event: DragEvent) => treeDragStart(event, { kind: "portal", id: portal._id })}
									onclick={(event) => handleListSelect({ kind: "portal", id: portal._id }, event, () => selectPortal(portal._id))}
									><Box /> {portal.name} · Portal</Button
								>
							</li>
						{/each}
					</ul>
				{/if}
				{#if duplicateNotice}
					<!-- Rendered outside the multi inspector: a duplicate often
					     collapses the selection onto a single clone, and the skip
					     feedback must survive that. -->
					<p
						class="text-xs text-amber-600"
						data-test="environment-duplicate-notice"
					>
						{duplicateNotice}
					</p>
				{/if}
				{#if multiSelected}
					<!-- Multi-selection inspector (issue 54): count summary, group
					     operations, and shared-field editing when the bag is one
					     kind. Names are never bulk-edited. -->
					<div
						class="grid gap-2 border-t pt-4"
						data-test="environment-multi-inspector"
					>
						{#if soloSelectedGroup}
							<!-- The one place "name" edits the group-thing itself; member
							     names are never bulk-edited (issues 54/59). -->
							<div class="grid gap-1.5">
								<Label for="environment-group-name">Group name</Label>
								<Input
									id="environment-group-name"
									data-test="environment-group-name"
									bind:value={groupDraftName}
									onchange={() => void commitGroupName()}
								/>
							</div>
						{/if}
						<h3 class="font-semibold" data-test="environment-multi-summary">
							{selectionSummary(selectionRefs)}
						</h3>
						{#if homogeneousKind === "room" || homogeneousKind === "hazard" || homogeneousKind === "object"}
							{@const members = homogeneousVolumeMembers}
							<fieldset class="grid gap-2">
								<legend class="text-sm font-medium">Position (m)</legend>
								<div class="grid grid-cols-3 gap-2">
									{#each ["x", "y", "z"] as axis}
										{@const shared = sharedNumber(members.map((member) => member.position[axis as keyof SpatialVector]))}
										<Input
											aria-label={`Selection position ${axis}`}
											data-test={`environment-multi-position-${axis}`}
											type="number"
											step="0.1"
											value={shared ?? ""}
											placeholder={shared === null ? "mixed" : undefined}
											onchange={(event) => void commitSharedVolumeAxis("position", axis as keyof SpatialVector, event.currentTarget.valueAsNumber)}
										/>
									{/each}
								</div>
							</fieldset>
							<fieldset class="grid gap-2">
								<legend class="text-sm font-medium">Dimensions (m)</legend>
								<div class="grid grid-cols-3 gap-2">
									{#each ["x", "y", "z"] as axis}
										{@const shared = sharedNumber(members.map((member) => member.dimensions[axis as keyof SpatialVector]))}
										<Input
											aria-label={`Selection dimension ${axis}`}
											data-test={`environment-multi-dimension-${axis}`}
											type="number"
											min="0.1"
											step="0.1"
											value={shared ?? ""}
											placeholder={shared === null ? "mixed" : undefined}
											onchange={(event) => void commitSharedVolumeAxis("dimensions", axis as keyof SpatialVector, event.currentTarget.valueAsNumber)}
										/>
									{/each}
								</div>
							</fieldset>
						{/if}
						{#if homogeneousKind === "object"}
							{@const sharedCover = sharedString(selectedObjects.map((object) => object.cover))}
							{@const sharedLoS = sharedString(selectedObjects.map((object) => object.lineOfSight))}
							{@const sharedPassage = sharedString(selectedObjects.map((object) => (object.kind === "door" ? "blocks" : object.passage)))}
							<div class="grid gap-1.5">
								<Label for="environment-multi-cover">Cover quality</Label>
								<Select.Root
									type="single"
									value={sharedCover ?? ""}
									onValueChange={(value) => void commitSharedObjectField("cover", value)}
								>
									<Select.Trigger
										id="environment-multi-cover"
										class="w-full"
										data-test="environment-multi-cover"
										>{sharedCover ?? "mixed"}</Select.Trigger
									>
									<Select.Content>
										{#each ["none", "minor", "moderate", "major"] as quality}
											<Select.Item value={quality} label={quality}
												>{quality}</Select.Item
											>
										{/each}
									</Select.Content>
								</Select.Root>
							</div>
							<div class="grid gap-1.5">
								<Label for="environment-multi-los">Line of sight</Label>
								<Select.Root
									type="single"
									value={sharedLoS ?? ""}
									onValueChange={(value) => void commitSharedObjectField("lineOfSight", value)}
								>
									<Select.Trigger
										id="environment-multi-los"
										class="w-full"
										data-test="environment-multi-los"
										>{sharedLoS ?? "mixed"}</Select.Trigger
									>
									<Select.Content>
										{#each ["permits", "obscures", "blocks"] as behavior}
											<Select.Item value={behavior} label={behavior}
												>{behavior}</Select.Item
											>
										{/each}
									</Select.Content>
								</Select.Root>
							</div>
							<div class="grid gap-1.5">
								<Label for="environment-multi-passage">Passage</Label>
								<Select.Root
									type="single"
									value={sharedPassage ?? ""}
									onValueChange={(value) => void commitSharedObjectField("passage", value)}
								>
									<Select.Trigger
										id="environment-multi-passage"
										class="w-full"
										data-test="environment-multi-passage"
										>{sharedPassage ?? "mixed"}</Select.Trigger
									>
									<Select.Content>
										{#each ["permits", "blocks"] as behavior}
											<Select.Item value={behavior} label={behavior}
												>{behavior}</Select.Item
											>
										{/each}
									</Select.Content>
								</Select.Root>
							</div>
						{/if}
						{#if homogeneousKind === "portal"}
							<fieldset class="grid gap-2">
								<legend class="text-sm font-medium">Position (m)</legend>
								<div class="grid grid-cols-3 gap-2">
									{#each ["x", "y", "z"] as axis}
										{@const shared = sharedNumber(selectedPortals.map((portal) => portal.position[axis as keyof SpatialVector]))}
										<Input
											aria-label={`Selection position ${axis}`}
											data-test={`environment-multi-position-${axis}`}
											type="number"
											step="0.1"
											value={shared ?? ""}
											placeholder={shared === null ? "mixed" : undefined}
											onchange={(event) => void commitSharedPortalNumber(axis as "x" | "y" | "z", event.currentTarget.valueAsNumber)}
										/>
									{/each}
								</div>
							</fieldset>
							<fieldset class="grid gap-2">
								<legend class="text-sm font-medium">Opening (m)</legend>
								<div class="grid grid-cols-2 gap-2">
									{#each ["width", "height"] as side}
										{@const shared = sharedNumber(selectedPortals.map((portal) => portal.planarDimensions[side as "width" | "height"]))}
										<Input
											aria-label={`Selection opening ${side}`}
											data-test={`environment-multi-${side}`}
											type="number"
											min="0.1"
											step="0.1"
											value={shared ?? ""}
											placeholder={shared === null ? "mixed" : undefined}
											onchange={(event) => void commitSharedPortalNumber(side as "width" | "height", event.currentTarget.valueAsNumber)}
										/>
									{/each}
								</div>
							</fieldset>
						{/if}
						<div class="flex flex-wrap gap-2">
							<Button
								variant="outline"
								title="Group selection (Ctrl/Cmd+G)"
								data-test="environment-group-selection"
								onclick={() => void groupSelection()}
								><Group />
								Group</Button
							>
							{#if soloSelectedGroup}
								<Button
									variant="outline"
									title="Ungroup (Ctrl/Cmd+Shift+G)"
									data-test="environment-ungroup-selection"
									onclick={() => void ungroupSelection()}
									><Ungroup />
									Ungroup</Button
								>
							{/if}
							<Button
								variant="outline"
								data-test="environment-duplicate-selection"
								onclick={() => void duplicateSelection()}
								><Copy />
								Duplicate</Button
							>
							<ConfirmRemoveDialog
								triggerLabel="Delete"
								triggerDataTest="environment-delete-selection"
								contentDataTest="environment-delete-selection-dialog"
								confirmDataTest="environment-delete-selection-confirm"
								confirmLabel="Delete selection"
								title={soloSelectedGroup
									? `Delete group "${soloSelectedGroup.name}": ${selectionSummary(selectionRefs)}?`
									: `Delete ${selectionSummary(selectionRefs)}?`}
								description={`This hard-deletes ${selectionSummary(selectionRefs)}. Rooms reshape the union; committed event snapshots remain readable.`}
								onConfirm={() => void deleteSelection()}
							/>
						</div>
					</div>
				{:else if selectedObject}
					<div
						class="grid gap-2 border-t pt-4"
						data-test="environment-object-inspector"
					>
						<h3 class="font-semibold">{selectedObject.name}</h3>
						<div class="grid gap-1.5">
							<Label for="environment-object-name">Object name</Label>
							<Input
								id="environment-object-name"
								data-test="environment-object-name"
								bind:value={objectDraftName}
								onchange={() => void commitObject()}
							/>
						</div>
						<fieldset class="grid gap-2">
							<legend class="text-sm font-medium">Position (m)</legend>
							<div class="grid grid-cols-3 gap-2">
								{#each ["x", "y", "z"] as axis}
									<Input
										aria-label={`Object position ${axis}`}
										data-test={`environment-object-position-${axis}`}
										type="number"
										step="0.1"
										bind:value={objectDraftPosition[axis as keyof SpatialVector]}
										onchange={() => void commitObject()}
									/>
								{/each}
							</div>
						</fieldset>
						<fieldset class="grid gap-2">
							<legend class="text-sm font-medium">Dimensions (m)</legend>
							<div class="grid grid-cols-3 gap-2">
								{#each ["x", "y", "z"] as axis}
									<Input
										aria-label={`Object dimension ${axis}`}
										data-test={`environment-object-dimension-${axis}`}
										type="number"
										min="0.1"
										step="0.1"
										bind:value={objectDraftDimensions[axis as keyof SpatialVector]}
										onchange={() => void commitObject()}
									/>
								{/each}
							</div>
						</fieldset>
						<div class="grid gap-1.5">
							<Label for="environment-object-cover">Cover quality</Label>
							<Select.Root
								type="single"
								value={objectDraftCover}
								onValueChange={(value) => {
										objectDraftCover = value as typeof objectDraftCover;
										void commitObject();
									}}
							>
								<Select.Trigger
									id="environment-object-cover"
									class="w-full"
									data-test="environment-object-cover"
									>{objectDraftCover}</Select.Trigger
								>
								<Select.Content>
									{#each ["none", "minor", "moderate", "major"] as quality}
										<Select.Item value={quality} label={quality}
											>{quality}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						<div class="grid gap-1.5">
							<Label for="environment-object-los">Line of sight</Label>
							<Select.Root
								type="single"
								value={objectDraftLineOfSight}
								onValueChange={(value) => {
										objectDraftLineOfSight = value as typeof objectDraftLineOfSight;
										void commitObject();
									}}
							>
								<Select.Trigger
									id="environment-object-los"
									class="w-full"
									data-test="environment-object-los"
									>{objectDraftLineOfSight}</Select.Trigger
								>
								<Select.Content>
									{#each ["permits", "obscures", "blocks"] as behavior}
										<Select.Item value={behavior} label={behavior}
											>{behavior}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						<div class="grid gap-1.5">
							<Label for="environment-object-passage">Passage</Label>
							<Select.Root
								type="single"
								value={selectedObject.kind === "door" ? "blocks" : objectDraftPassage}
								disabled={selectedObject.kind === "door"}
								onValueChange={(value) => {
										objectDraftPassage = value as typeof objectDraftPassage;
										void commitObject();
									}}
							>
								<Select.Trigger
									id="environment-object-passage"
									class="w-full"
									data-test="environment-object-passage"
									>{selectedObject.kind === "door" ? "blocks (closed Door)" : objectDraftPassage}</Select.Trigger
								>
								<Select.Content>
									{#each ["permits", "blocks"] as behavior}
										<Select.Item value={behavior} label={behavior}
											>{behavior}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						<div class="grid gap-1.5">
							<Label for="environment-object-boundary"
								>Boundary replacement</Label
							>
							<Select.Root
								type="single"
								value={objectDraftBoundaryAxis}
								onValueChange={(value) => {
										if (selectedObject.kind === "door") {
											void setDoorFacing(value as "x" | "y" | "z");
										} else {
											objectDraftBoundaryAxis = value as typeof objectDraftBoundaryAxis;
											void commitObject();
										}
									}}
							>
								<Select.Trigger
									id="environment-object-boundary"
									class="w-full"
									data-test="environment-object-boundary"
									>{boundaryAxisLabel(objectDraftBoundaryAxis, selectedObject.kind === "door")}</Select.Trigger
								>
								<Select.Content>
									{#if selectedObject.kind !== "door"}
										<Select.Item value="none" label="No boundary replacement"
											>No boundary replacement</Select.Item
										>
									{/if}
									{#each ["x", "y", "z"] as axis}
										<Select.Item
											value={axis}
											label={boundaryAxisLabel(axis as "x" | "y" | "z", selectedObject.kind === "door")}
											>{axis.toUpperCase()}
											{selectedObject.kind === "door" ? " wall" : " axis"}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						{#if selectedObject.kind === "door"}
							<div class="grid gap-1.5">
								<Label for="environment-object-default-state"
									>Default state</Label
								>
								<Select.Root
									type="single"
									value={objectDraftDefaultOpen ? "open" : "closed"}
									onValueChange={(value) => {
											objectDraftDefaultOpen = value === "open";
											void commitObject();
										}}
								>
									<Select.Trigger
										id="environment-object-default-state"
										class="w-full"
										data-test="environment-object-default-state"
										>{objectDraftDefaultOpen ? "Open by default" : "Closed by default"}</Select.Trigger
									>
									<Select.Content>
										<Select.Item value="closed" label="Closed by default"
											>Closed by default</Select.Item
										>
										<Select.Item value="open" label="Open by default"
											>Open by default</Select.Item
										>
									</Select.Content>
								</Select.Root>
							</div>
						{/if}
						{#if objectDraftHealth}
							<fieldset
								class="grid gap-2"
								data-test="environment-object-health"
							>
								<legend class="text-sm font-medium">Health profile</legend>
								<div class="grid grid-cols-2 gap-2">
									<div class="grid gap-1">
										<Label for="environment-object-health-energy"
											>Energy Armor</Label
										>
										<Input
											id="environment-object-health-energy"
											data-test="environment-object-health-energy"
											type="number"
											min="0"
											step="1"
											bind:value={objectDraftHealth.energyArmor}
											onchange={() => void commitObject()}
										/>
									</div>
									<div class="grid gap-1">
										<Label for="environment-object-health-kinetic"
											>Kinetic Armor</Label
										>
										<Input
											id="environment-object-health-kinetic"
											data-test="environment-object-health-kinetic"
											type="number"
											min="0"
											step="1"
											bind:value={objectDraftHealth.kineticArmor}
											onchange={() => void commitObject()}
										/>
									</div>
									<div class="grid gap-1">
										<Label for="environment-object-health-wound"
											>Wound Threshold</Label
										>
										<Input
											id="environment-object-health-wound"
											data-test="environment-object-health-wound"
											type="number"
											min="1"
											step="1"
											bind:value={objectDraftHealth.woundThreshold}
											onchange={() => void commitObject()}
										/>
									</div>
									<div class="grid gap-1">
										<Label for="environment-object-health-destruction"
											>Destruction Rating</Label
										>
										<Input
											id="environment-object-health-destruction"
											data-test="environment-object-health-destruction"
											type="number"
											min="1"
											step="1"
											bind:value={objectDraftHealth.destructionRating}
											onchange={() => void commitObject()}
										/>
									</div>
								</div>
								{#if selectedObject.kind !== "door"}
									<Button
										variant="outline"
										size="sm"
										data-test="environment-object-health-remove"
										onclick={() => void removeObjectHealth()}
										>Remove health profile</Button
									>
								{/if}
							</fieldset>
						{:else}
							<Button
								variant="outline"
								size="sm"
								data-test="environment-object-health-add"
								onclick={() => void addObjectHealth()}
								>Add health profile</Button
							>
						{/if}
						{#if !selectedObject.itemId && selectedObject.itemNameAnnotation}
							<p
								class="text-xs text-amber-600"
								data-test="environment-object-item-annotation"
							>
								Imported item link "{selectedObject.itemNameAnnotation}" —
								re-link to a campaign Item by hand.
							</p>
						{/if}
						{#if !selectedObject.controlDefinitionId && selectedObject.controlDefinitionNameAnnotation}
							<p
								class="text-xs text-amber-600"
								data-test="environment-object-control-annotation"
							>
								Imported mesh control "{selectedObject.controlDefinitionNameAnnotation}"
								— re-link below.
							</p>
						{/if}
						<div class="grid gap-1.5">
							<Label for="environment-object-control">Mesh control</Label>
							<Select.Root
								type="single"
								value={selectedObject.controlDefinitionId ?? "none"}
								onValueChange={(value) => void onSetObjectControl(selectedObject._id, value === "none" ? null : value)}
							>
								<Select.Trigger
									id="environment-object-control"
									class="w-full"
									data-test="environment-object-control"
									>{controlDefinitions.find((definition) => definition._id === selectedObject.controlDefinitionId)?.name ?? "No mesh control"}</Select.Trigger
								>
								<Select.Content>
									<Select.Item value="none" label="No mesh control"
										>No mesh control</Select.Item
									>
									{#each controlDefinitions as definition}
										<Select.Item value={definition._id} label={definition.name}
											>{definition.name}
											· {definition.kind}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						{#if mode === "edit"}
							<Button
								variant="destructive"
								data-test="environment-delete-object"
								onclick={() => void onRemoveObject(selectedObject._id)}
								><Trash2 />
								Delete Object</Button
							>
						{/if}
					</div>
				{:else if selectedHazard}
					<div
						class="grid gap-2 border-t pt-4"
						data-test="environment-hazard-inspector"
					>
						<h3 class="font-semibold">{selectedHazard.name}</h3>
						<p class="text-xs text-muted-foreground">
							Hazard volume only; consequences are GM-adjudicated.
						</p>
						{#if mode === "edit"}
							<Label for="environment-hazard-name">Hazard name</Label>
							<Input
								id="environment-hazard-name"
								data-test="environment-hazard-name"
								bind:value={hazardDraftName}
								onchange={() => void commitHazard()}
							/>
							<fieldset class="grid gap-2">
								<legend class="text-sm font-medium">Position (m)</legend>
								<div class="grid grid-cols-3 gap-2">
									{#each ["x", "y", "z"] as axis}
										<Input
											aria-label={`Hazard position ${axis}`}
											data-test={`environment-hazard-position-${axis}`}
											type="number"
											step="0.1"
											bind:value={hazardDraftPosition[axis as keyof SpatialVector]}
											onchange={() => void commitHazard()}
										/>
									{/each}
								</div>
							</fieldset>
							<fieldset class="grid gap-2">
								<legend class="text-sm font-medium">Dimensions (m)</legend>
								<div class="grid grid-cols-3 gap-2">
									{#each ["x", "y", "z"] as axis}
										<Input
											aria-label={`Hazard dimension ${axis}`}
											data-test={`environment-hazard-dimension-${axis}`}
											type="number"
											min="0.1"
											step="0.1"
											bind:value={hazardDraftDimensions[axis as keyof SpatialVector]}
											onchange={() => void commitHazard()}
										/>
									{/each}
								</div>
							</fieldset>
							<Button
								variant="destructive"
								data-test="environment-delete-hazard"
								onclick={() => void onRemoveHazard(selectedHazard._id)}
								><Trash2 />
								Delete Hazard</Button
							>
						{/if}
					</div>
				{:else if selectedPortal}
					<div
						class="grid gap-2 border-t pt-4"
						data-test="environment-portal-inspector"
					>
						<h3 class="font-semibold">{selectedPortal.name}</h3>
						{#if selectedPortal.linked === false}
							<!-- An unlinked half (issue 47): authoring structure only until
							     the GM completes the pair. -->
							<p
								class="text-xs text-amber-600"
								data-test="environment-portal-unlinked"
							>
								Unlinked — no transition renders and movement skips it until it
								is linked to another unlinked Portal.
							</p>
							{#if unlinkedPortals.filter((candidate) => candidate._id !== selectedPortal._id).length > 0}
								<div class="grid gap-1.5">
									<Label for="environment-portal-link">Link with</Label>
									<Select.Root
										type="single"
										value={newLinkPortalId}
										onValueChange={(value) => (newLinkPortalId = value)}
									>
										<Select.Trigger
											id="environment-portal-link"
											class="w-full"
											data-test="environment-portal-link-select"
											>{unlinkedPortals.find((candidate) => candidate._id === newLinkPortalId)?.name ?? "Select unlinked Portal"}</Select.Trigger
										>
										<Select.Content>
											{#each unlinkedPortals.filter((candidate) => candidate._id !== selectedPortal._id) as candidate}
												<Select.Item
													value={candidate._id}
													label={`${candidate.name} · ${candidate.environmentName}`}
													>{candidate.name}
													· {candidate.environmentName}</Select.Item
												>
											{/each}
										</Select.Content>
									</Select.Root>
									<Button
										variant="outline"
										disabled={!newLinkPortalId}
										data-test="environment-portal-link"
										onclick={() => {
											const other = newLinkPortalId;
											newLinkPortalId = "";
											void onLinkPortal(selectedPortal._id, other);
										}}
										>Link Portals</Button
									>
								</div>
							{:else}
								<p class="text-xs text-muted-foreground">
									No other unlinked Portals in this campaign to link with.
								</p>
							{/if}
						{:else}
							<p class="text-xs text-muted-foreground">
								{selectedPortal.destination
										? `To ${selectedPortal.destination.environmentName}`
										: "Linked endpoint in another Environment"}
							</p>
							<Button
								variant="outline"
								size="sm"
								data-test="environment-portal-unlink"
								onclick={() => void onUnlinkPortal(selectedPortal._id)}
								>Unlink</Button
							>
						{/if}
						<div class="grid gap-1.5">
							<Label for="environment-portal-name">Portal name</Label>
							<Input
								id="environment-portal-name"
								data-test="environment-portal-name"
								bind:value={portalDraftName}
								onchange={() => void commitPortal()}
							/>
						</div>
						<fieldset class="grid gap-2">
							<legend class="text-sm font-medium">Position (m)</legend>
							<div class="grid grid-cols-3 gap-2">
								{#each ["x", "y", "z"] as axis}
									<Input
										aria-label={`Portal position ${axis}`}
										data-test={`environment-portal-position-${axis}`}
										type="number"
										step="0.1"
										bind:value={portalDraftPosition[axis as keyof SpatialVector]}
										onchange={() => void commitPortal()}
									/>
								{/each}
							</div>
						</fieldset>
						<div class="grid gap-1.5">
							<Label for="environment-portal-axis">Plane axis</Label>
							<Select.Root
								type="single"
								value={portalDraftAxis}
								onValueChange={(value) => {
										portalDraftAxis = value as typeof portalDraftAxis;
										void commitPortal();
									}}
							>
								<Select.Trigger
									id="environment-portal-axis"
									class="w-full"
									data-test="environment-portal-axis"
									>{portalDraftAxis.toUpperCase()}</Select.Trigger
								>
								<Select.Content>
									{#each ["x", "y", "z"] as axis}
										<Select.Item value={axis} label={axis.toUpperCase()}
											>{axis.toUpperCase()}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						<fieldset class="grid gap-2">
							<legend class="text-sm font-medium">Opening (m)</legend>
							<div class="grid grid-cols-2 gap-2">
								<div class="grid gap-1">
									<Label for="environment-portal-width">Width</Label>
									<Input
										id="environment-portal-width"
										data-test="environment-portal-width"
										type="number"
										min="0.1"
										step="0.1"
										bind:value={portalDraftWidth}
										onchange={() => void commitPortal()}
									/>
								</div>
								<div class="grid gap-1">
									<Label for="environment-portal-height">Height</Label>
									<Input
										id="environment-portal-height"
										data-test="environment-portal-height"
										type="number"
										min="0.1"
										step="0.1"
										bind:value={portalDraftHeight}
										onchange={() => void commitPortal()}
									/>
								</div>
							</div>
						</fieldset>
						<div class="grid gap-1.5">
							<Label for="environment-portal-gate">Door gate</Label>
							<Select.Root
								type="single"
								value={portalDraftGateId}
								onValueChange={(value) => {
										portalDraftGateId = value;
										void commitPortal();
									}}
							>
								<Select.Trigger
									id="environment-portal-gate"
									class="w-full"
									data-test="environment-portal-gate"
									>{environmentDoors.find((door) => door._id === portalDraftGateId)?.name ?? "No gate"}</Select.Trigger
								>
								<Select.Content>
									<Select.Item value="none" label="No gate"
										>No gate</Select.Item
									>
									{#each environmentDoors as door}
										<Select.Item value={door._id} label={door.name}
											>{door.name}</Select.Item
										>
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						<ConfirmRemoveDialog
							triggerLabel="Delete"
							triggerDataTest="environment-delete-portal"
							contentDataTest="environment-delete-portal-dialog"
							confirmDataTest="environment-delete-portal-confirm"
							confirmLabel="Delete Portal"
							title={`Delete ${selectedPortal.name}?`}
							description={`This hard-deletes ${selectedPortal.name} and its endpoint in the linked Environment. Committed event snapshots remain readable.`}
							onConfirm={() => void onRemovePortal(selectedPortal._id)}
						/>
					</div>
				{/if}
			</div>
		</div>
	{/if}

	{#if mode === "play" && ((environment.objects ?? []).length > 0 || (environment.hazards ?? []).length > 0 || (environment.portals ?? []).length > 0)}
		{#if (environment.portals ?? []).length > 0}
			<div class="grid gap-2" data-test="environment-portal-list">
				<p class="text-xs font-medium uppercase tracking-label">Transitions</p>
				{#each environment.portals ?? [] as portal}
					<!-- The DOM twin of clicking the transition in the scene: same
					     activation, usable without WebGL and by assistive tech. -->
					<button
						type="button"
						class="rounded-sm border px-3 py-2 text-left hover:bg-muted/40"
						data-test={`environment-portal-${portal._id}`}
						onclick={() => onActivatePortal(portal._id)}
					>
						<p class="truncate font-medium" title={portal.name}>
							{portal.name}
						</p>
						<p class="text-xs text-muted-foreground">
							{portalDestinationText(portal)}{portalGateText(portal)}
						</p>
					</button>
				{/each}
			</div>
		{/if}

		<div class="grid gap-2" data-test="environment-play-features">
			<p class="text-xs font-medium uppercase tracking-label">Scene features</p>
			<ul class="grid gap-1" data-test="environment-object-list">
				{#each environment.objects ?? [] as object}
					<li>
						<!-- Stacked layout, not a single truncating line (issue 72): the
						     name and status compete for one row's width at the panel's
						     fixed 19rem, which used to truncate the status text mid-word
						     ("...DOOR · OPE…"). The status line wraps on its own row
						     instead of forcing everything onto one. -->
						<Button
							class="h-auto w-full justify-start gap-2 px-3 py-2 text-left"
							variant={object._id === selectedObjectId ? "secondary" : "ghost"}
							data-test={`environment-object-${object._id}`}
							onclick={() => selectObject(object._id)}
						>
							<Box class="mt-0.5 shrink-0" />
							<span class="min-w-0">
								<span class="block truncate font-medium" title={object.name}
									>{object.name}</span
								>
								<span class="block text-xs text-muted-foreground">
									{object.kind === "door" ? "Door" : object.kind}
									{#if object.kind === "door"}
										· {(object.open ?? object.defaultOpen) ? "Open" : "Closed"}
									{/if}
									{#if object.damageState}
										·
										{object.damageState.damageTaken}
										damage{object.damageState.destroyed ? " · Destroyed" : ""}
									{/if}
								</span>
							</span>
						</Button>
					</li>
				{/each}
				{#each environment.hazards ?? [] as hazard}
					<li
						class="rounded-sm border px-3 py-2"
						data-test={`environment-hazard-${hazard._id}`}
					>
						<p class="truncate font-medium" title={hazard.name}>
							{hazard.name}
						</p>
						<p class="text-xs text-amber-600">
							Hazard volume · GM adjudication
						</p>
					</li>
				{/each}
			</ul>
		</div>
	{/if}

	{#if mode === "play" && selectedObject}
		<div
			class="grid gap-2 border-t pt-4"
			data-test="environment-object-inspector"
		>
			<h3 class="font-semibold">{selectedObject.name}</h3>
			<p class="text-xs text-muted-foreground">
				Cover {selectedObject.cover} · LoS {selectedObject.lineOfSight} ·
				Passage {selectedObject.passage}
			</p>
			{#if selectedObject.kind === "door"}
				{#if selectedObject.controlLink}
					<p class="text-xs" data-test="selected-object-control">
						{selectedObject.controlLink.status === "available" ? `Mesh control: ${selectedObject.controlLink.name}. Physical interaction remains a separate action.` : selectedObject.controlLink.reason}
					</p>
				{/if}
				<p class="font-mono text-xs" data-test="selected-door-state">
					{(selectedObject.open ?? selectedObject.defaultOpen) ? "Open" : "Closed"}
				</p>
			{/if}
		</div>
	{/if}

	{#if (environment.occupants ?? []).length > 0}
		<div class="grid gap-2" data-test="environment-occupant-list">
			<p class="text-xs font-medium uppercase tracking-label">Occupants</p>
			<ul class="grid gap-1">
				{#each environment.occupants ?? [] as occupant}
					<li>
						<Button
							class="h-auto w-full justify-start px-3 py-2 text-left"
							variant="ghost"
							data-test={`environment-occupant-${occupant.morphId}`}
							disabled={!occupant.campaignCharacterId && !occupantFocusable(occupant)}
							onclick={() => {
								if (occupant.campaignCharacterId)
									onSelectTarget({ kind: "character", id: occupant.campaignCharacterId });
								focusOccupant(occupant.morphId);
							}}
						>
							<!-- Occupant rows show identity and placement/transition status
								     only (issue 72) — damage and a live position already read
								     off the nameplate and the session roster, so this row
								     never repeats them. The occupied volume itself stays
								     available in detail contexts (issue 30). -->
							<span class="min-w-0">
								<span class="block truncate font-medium" title={occupant.name}
									>{occupant.name}</span
								>
								<span class="block text-xs text-muted-foreground">
									{occupantStatusLabel(occupant)}
									{#if hazardsForOccupant(occupant).length > 0}
										<span
											class="block text-amber-600"
											data-test={`environment-occupant-hazards-${occupant.morphId}`}
											>Hazard overlap:
											{hazardsForOccupant(occupant).map((hazard) => hazard.name).join(", ")}</span
										>
									{/if}
								</span>
							</span>
						</Button>
					</li>
				{/each}
			</ul>
		</div>
	{/if}

	<div class="grid gap-2">
		{#if environment.rooms.length === 0}
			<p class="text-sm text-muted-foreground">No Rooms yet.</p>
		{:else if ungroupedRooms.length > 0}
			<ul class="grid gap-1" data-test="environment-scene-list">
				{#each ungroupedRooms as room}
					<li>
						<Button
							class="w-full justify-start"
							variant={selectionIncludes(selectionRefs, { kind: "room", id: room._id }) ? "secondary" : "ghost"}
							data-test={`environment-room-${room._id}`}
							draggable={mode === "edit" ? "true" : undefined}
							ondragstart={(event: DragEvent) => treeDragStart(event, { kind: "room", id: room._id })}
							onclick={(event) => handleListSelect({ kind: "room", id: room._id }, event, () => selectRoom(room._id))}
						>
							<Box /> {roomDisplayName(room.name)}
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</div>

	{#if selectedRoom}
		<div
			class="grid gap-3 border-t pt-4"
			data-test="environment-room-inspector"
		>
			{#if mode === "edit"}
				<div class="grid gap-1.5">
					<Label for="environment-room-name">Room name</Label>
					<Input
						id="environment-room-name"
						data-test="environment-room-name"
						bind:value={draftName}
						onchange={() => void commitRoom()}
					/>
				</div>
				<fieldset class="grid gap-2">
					<legend class="mb-1 text-sm font-medium">Position (m)</legend>
					<div class="grid grid-cols-3 gap-2">
						{#each ["x", "y", "z"] as axis}
							<div>
								<Label for={`room-position-${axis}`}
									>{axis.toUpperCase()}</Label
								>
								<Input
									id={`room-position-${axis}`}
									data-test={`environment-position-${axis}`}
									type="number"
									step="0.1"
									bind:value={draftPosition[axis as keyof SpatialVector]}
									onchange={() => void commitRoom()}
								/>
							</div>
						{/each}
					</div>
				</fieldset>
				<fieldset class="grid gap-2">
					<legend class="mb-1 text-sm font-medium">Dimensions (m)</legend>
					<div class="grid grid-cols-3 gap-2">
						{#each ["x", "y", "z"] as axis}
							<div>
								<Label for={`room-dimension-${axis}`}
									>{axis.toUpperCase()}</Label
								>
								<Input
									id={`room-dimension-${axis}`}
									data-test={`environment-dimension-${axis}`}
									type="number"
									min="0.1"
									step="0.1"
									bind:value={draftDimensions[axis as keyof SpatialVector]}
									onchange={() => void commitRoom()}
								/>
							</div>
						{/each}
					</div>
				</fieldset>
				<div class="flex gap-2">
					<ConfirmRemoveDialog
						triggerLabel="Delete"
						triggerDataTest="environment-delete-room"
						contentDataTest="environment-delete-room-dialog"
						confirmDataTest="environment-delete-room-confirm"
						confirmLabel="Delete Room"
						title={`Delete ${roomDisplayName(selectedRoom.name)}?`}
						description={`This hard-deletes ${roomDisplayName(selectedRoom.name)} and reshapes the Room union. Doors that relied on its boundaries become unsupported rather than deleted, and committed event snapshots remain readable.`}
						onConfirm={() => void onRemoveRoom(selectedRoom._id)}
					/>
				</div>
			{:else}
				<h3
					class="truncate font-semibold"
					title={roomDisplayName(selectedRoom.name)}
				>
					{roomDisplayName(selectedRoom.name)}
				</h3>
				<p class="font-mono text-xs text-muted-foreground">
					Position {formatPosition(selectedRoom.position)}
				</p>
				<p class="font-mono text-xs text-muted-foreground">
					Size {formatDimensions(selectedRoom.dimensions)}
				</p>
			{/if}
		</div>
	{/if}
{/snippet}

{#if inspectorIsMobile.current}
	<Sheet.Root bind:open={inspectorSheetOpen}>
		<Sheet.Content side="bottom" class="max-h-[75dvh]">
			<div
				class="grid content-start gap-4 overflow-y-auto p-4"
				data-test="environment-inspector"
			>
				{@render inspectorPanel()}
			</div>
		</Sheet.Content>
	</Sheet.Root>
{/if}
