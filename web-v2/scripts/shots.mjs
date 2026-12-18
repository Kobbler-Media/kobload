// Responsive screenshots against a running dev server and API rig:
//   SHOTS_EMAIL=… SHOTS_PASSWORD=… node scripts/shots.mjs <outDir> <path>[,<path>…] [widths]
// A path may end with "#click=<css>" to click something before the shot.
import { chromium } from 'playwright';
import { mkdirSync } from 'node:fs';

const [out = 'shots', pathsArg = '/', widthsArg = '390,768,1024,1440,2560'] = process.argv.slice(2);
const base = process.env.SHOTS_BASE ?? 'http://localhost:5197';
const widths = widthsArg.split(',').map(Number);
mkdirSync(out, { recursive: true });

const browser = await chromium.launch();
const ctx = await browser.newContext({ deviceScaleFactor: 1 });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));

await page.goto(base + '/login');
await page.fill('input[type=email]', process.env.SHOTS_EMAIL ?? 'admin@localhost');
await page.fill('input[type=password]', process.env.SHOTS_PASSWORD ?? 'kob-dev-password');
await page.click('button[type=submit]');
await page.waitForURL((u) => !u.pathname.endsWith('/login'));

for (const spec of pathsArg.split(',')) {
	const [path, action] = spec.split('#');
	for (const w of widths) {
		await page.setViewportSize({ width: w, height: w <= 430 ? 844 : w >= 2000 ? 1440 : 900 });
		await page.goto(base + path, { waitUntil: 'networkidle' });
		await page.waitForTimeout(900);
		if (action?.startsWith('click=')) {
			await page.click(action.slice(6));
			await page.waitForTimeout(500);
		}
		if (action?.startsWith('scroll=')) {
			await page.mouse.wheel(0, Number(action.slice(7)));
			await page.waitForTimeout(800);
		}
		const name =
			(path.replace(/[^a-z0-9]+/gi, '_') || 'home') +
			(action ? '_' + action.replace(/[^a-z0-9]+/gi, '') : '') +
			'_' +
			w +
			'.png';
		await page.screenshot({ path: `${out}/${name}` });
		console.log(`${out}/${name}`);
	}
}
if (errors.length) console.log('ERRORS:\n' + [...new Set(errors)].join('\n'));
await browser.close();
