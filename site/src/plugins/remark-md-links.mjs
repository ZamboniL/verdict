// Lets the doc pages link to each other the way they read on GitHub, by file
// name: [Keys](keys.md) or [UI](configuration.md#ui). At build time each link
// becomes the page's URL on the site, so `keys.md` turns into `/verdict/docs/keys/`.
import { visit } from 'unist-util-visit';

const MD_LINK = /^(?:\.\/)?([\w-]+)\.md(#.*)?$/;

export default function remarkMdLinks({ base }) {
	const root = base.replace(/\/$/, '');
	return (tree) => {
		visit(tree, ['link', 'definition'], (node) => {
			const match = MD_LINK.exec(node.url);
			if (!match) return;
			const [, page, hash = ''] = match;
			const path = page === 'index' ? '' : `${page}/`;
			node.url = `${root}/docs/${path}${hash}`;
		});
	};
}
