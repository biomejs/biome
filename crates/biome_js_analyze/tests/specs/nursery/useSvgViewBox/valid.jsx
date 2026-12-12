/* should not generate diagnostics */
<>
	<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" /></svg>
	<svg viewBox={"0 0 24 24"} />
	<svg viewBox={`0 0 ${width} ${height}`} />
	<svg viewBox={bounds} />
	<svg viewBox={getBounds()} />
	<svg viewBox={getBounds``} />
	<svg viewBox="" viewBox="0 0 24 24" />
	<svg {...props} />
	<svg viewBox="" {...props} />
	<svg {...props} viewBox="0 0 24 24" />
	<Svg />
	<SVG />
	<Icon.svg />
	<icons:svg />
	<symbol />
</>;

const IconWithBounds = (undefined) => <svg viewBox={undefined} />;
<svg viewBox={"\07"} />;
<svg viewBox="\t" />;
