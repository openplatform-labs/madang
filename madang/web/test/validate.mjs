// Validates the catalog, every fixture and every screen of the mock server with Ajv. Exits 1 on any problem.
import {COMPONENTS} from '../tools/catalog-defs.mjs';
import {createValidator} from '../tools/validator.mjs';
import {EXAMPLES} from './fixtures/examples.mjs';
import {VARIANTS} from './fixtures/variants.mjs';
import {MockApp} from './mock/app.mjs';

const validator = createValidator();
let failed = 0;
const report = (label, problems) => {
  if (problems.length) failed += 1;
  console.log(problems.length ? `FAIL ${label}` : `ok   ${label}`);
  for (const p of problems) console.log(`     ${p}`);
};

report('catalog.json against catalog_definition.json', validator.checkCatalog());
report('every component has an example', Object.keys(COMPONENTS).filter(k => !EXAMPLES[k]));
for (const [name, message] of Object.entries(EXAMPLES)) report(`example ${name}`, validator.session().check([message]));
for (const [name, message] of Object.entries(VARIANTS)) report(`variant ${name}`, validator.session().check([message]));

// Walks the mock server through its screens; the browser tests check the rest of its answers while they run.
const app = new MockApp();
const session = validator.session();
let turn = 0;
const act = (label, name, context) => report(`mock ${label}`, session.check(app.handle({
  messages: name ? [{version: '1.0', action: {name, context, surfaceId: 'main', sourceComponentId: 'root', timestamp: ''}}] : [], metadata: {rid: String(++turn)},
})));
act('login');
act('home', 'auth.login', {login: 'admin', password: 'madang'});
for (const location of ['list/sale.order', 'list/crm.lead', 'report', 'report/months', 'form/sale.order/12', 'form/sale.order/13', 'form/sale.order/new', 'list/stock']) act(location, 'nav.open', {location});
act('edit', 'form.edit', {id: '12'});

process.exitCode = failed ? 1 : 0;
