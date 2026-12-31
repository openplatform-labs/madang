// Lets a check change the program below the same data. Import it before whatever starts the program: it puts links in the
// place of the two paths on the command line, and `next()` points them to the third and the fourth.
import {mkdtempSync, rmSync, symlinkSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';

const [first, second] = [process.argv.slice(2, 4), process.argv.slice(4, 6)].map(pair => pair.map(path => resolve(path)));
const place = mkdtempSync(join(tmpdir(), 'madang-versions-'));
const links = ['program', 'assets'].map(name => join(place, name));

function point(paths) {
  links.forEach((link, i) => {
    rmSync(link, {force: true});
    symlinkSync(paths[i], link);
  });
}
point(first);
process.argv.splice(2, 4, ...links);
process.on('exit', () => rmSync(place, {recursive: true, force: true}));

export const hasNext = second.length === 2;
/** From the next start on. */
export const next = () => point(second);
