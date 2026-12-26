// The program with the example module, in a browser. From extensions/, after `cargo build --release` here and with the page
// built in the platform:
//   node test/hint.mjs target/release/example platform/assets
import assert from 'node:assert/strict';
import {openTeam} from '../platform/web/test/flow/team.mjs';

const {office, team: {admin}} = await openTeam('hint', ['admin']);

await office.work({
  async 'the customer says where to deliver'() {
    await admin.arrive();
    await admin.visit('list/res.partner');
    await admin.openRow('푸른고래섬');
    await admin.reads({delivery_hint: '뒷문으로 들어와 주십시오'});
    await admin.shot('customer');
  },

  async 'the messages keep to the schema'() {
    office.checkMessages();
    admin.quiet();
    office.clean();
  },
});
