// `node test/mock-server.mjs [port]`: try the client without the real server. Account admin, password madang.
import {startMock} from './mock/server.mjs';

const mock = await startMock(Number(process.argv[2] ?? 8930));
console.log(`${mock.url}  (gallery: ${mock.url}/#/gallery/DataTable)`);
