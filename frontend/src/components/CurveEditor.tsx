import type { PointerEvent } from "react";

export type CurveEditorPoint = [number, number];

type Props = {
	size: number;
	path: string;
	points: CurveEditorPoint[];
	ariaLabel: string;
	guideLines?: [CurveEditorPoint, CurveEditorPoint][];
	onCanvasPointerDown?: (event: PointerEvent<SVGSVGElement>) => void;
	onPointerMove?: (event: PointerEvent<SVGSVGElement>) => void;
	onInteractionEnd?: (event: PointerEvent<SVGSVGElement>) => void;
	onPointPointerDown?: (
		index: number,
		event: PointerEvent<SVGCircleElement>,
	) => void;
};

const CurveEditor = ({
	size,
	path,
	points,
	ariaLabel,
	guideLines = [],
	onCanvasPointerDown,
	onPointerMove,
	onInteractionEnd,
	onPointPointerDown,
}: Props) => (
	<svg
		viewBox={`0 0 ${size} ${size}`}
		role="img"
		aria-label={ariaLabel}
		className="aspect-square w-full touch-none overflow-visible"
		onPointerDown={onCanvasPointerDown}
		onPointerMove={onPointerMove}
		onPointerUp={onInteractionEnd}
		onPointerCancel={onInteractionEnd}
	>
		<path
			d={`M 0 ${size} L ${size} 0`}
			fill="none"
			stroke="currentColor"
			strokeOpacity=".25"
			strokeDasharray="3 3"
		/>
		{guideLines.map(([[x1, y1], [x2, y2]], index) => (
			<path
				key={`guide-${index}`}
				d={`M ${x1 * size} ${(1 - y1) * size} L ${x2 * size} ${(1 - y2) * size}`}
				fill="none"
				stroke="currentColor"
				strokeOpacity=".4"
			/>
		))}
		<path
			d={path}
			fill="none"
			stroke="currentColor"
			strokeWidth="2"
		/>
		{points.map(([x, y], index) => (
			<circle
				key={index}
				cx={x * size}
				cy={(1 - y) * size}
				r="6"
				strokeWidth="2"
				className="cursor-grab touch-none fill-primary stroke-background"
				onPointerDown={(event) => {
					event.preventDefault();
					event.stopPropagation();
					event.currentTarget.ownerSVGElement?.setPointerCapture(
						event.pointerId,
					);
					onPointPointerDown?.(index, event);
				}}
			/>
		))}
	</svg>
);

export default CurveEditor;
