import { useEffect } from "react";

const outer = 1;

export function PropComponent({ slug }: { slug: string }) {
	useEffect(() => {
		window.scrollTo(0, 0);
	}, [slug]);

	useEffect(() => {
		window.scrollTo(0, 0);
	}, [outer]);

	return null;
}

export const ArrowComponent = (props: { id: string }) => {
	useEffect(() => {
		window.scrollTo(0, 0);
	}, [props]);

	return null;
};

export function useCustomEffect(value: string) {
	useEffect(() => {
		window.scrollTo(0, 0);
	}, [value]);
}
