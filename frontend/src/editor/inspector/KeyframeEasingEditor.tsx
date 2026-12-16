import { useRef } from "react";
import CurveEditor from "~/components/CurveEditor";
import { useI18n } from "~/features/i18n/useI18n";

type Curve = [number, number, number, number];
const SIZE = 180;
const DEFAULT_CURVE: Curve = [0, 0, 1, 1];

type Props = {
	value?: Curve | null;
	onChange: (curve: Curve) => void;
};

const KeyframeEasingEditor = ({ value, onChange }: Props) => {
	const { t } = useI18n();
	const dragging = useRef<1 | 2 | null>(null);
	const curve = value ?? DEFAULT_CURVE;
	const point = (index: 1 | 2) =>
		[index === 1 ? curve[0] : curve[2], index === 1 ? curve[1] : curve[3]] as [
			number,
			number,
		];
	const updatePoint = (event: React.PointerEvent<SVGSVGElement>) => {
		if (dragging.current == null) return;
		const rect = event.currentTarget.getBoundingClientRect();
		const x = Math.max(
			0,
			Math.min(1, (event.clientX - rect.left) / rect.width),
		);
		const y =
			1 - Math.max(-1, Math.min(2, (event.clientY - rect.top) / rect.height));
		const next: Curve = [...curve];
		if (dragging.current === 1) {
			next[0] = Math.min(x, next[2]);
			next[1] = y;
		} else {
			next[2] = Math.max(x, next[0]);
			next[3] = y;
		}
		onChange(next);
	};
	return (
		<div className="w-52 select-none">
			<div className="mb-2 text-sm font-semibold">
				{t("inspector.clip.easing")}
			</div>
			<CurveEditor
				size={SIZE}
				ariaLabel={t("inspector.clip.easing")}
				points={[point(1), point(2)]}
				path={`M 0 ${SIZE} C ${curve[0] * SIZE} ${(1 - curve[1]) * SIZE} ${curve[2] * SIZE} ${(1 - curve[3]) * SIZE} ${SIZE} 0`}
				guideLines={[
					[[0, 0], point(1)],
					[[1, 1], point(2)],
				]}
				onPointerMove={updatePoint}
				onInteractionEnd={() => {
					dragging.current = null;
				}}
				onPointPointerDown={(index) => {
					dragging.current = index === 0 ? 1 : 2;
				}}
			/>
			<div className="grid grid-cols-4 gap-1 pt-2 text-center text-xs text-foreground-muted">
				{(["x1", "y1", "x2", "y2"] as const).map((label, i) => (
					<span key={label}>
						{label} {curve[i].toFixed(2)}
					</span>
				))}
			</div>
		</div>
	);
};

export default KeyframeEasingEditor;
