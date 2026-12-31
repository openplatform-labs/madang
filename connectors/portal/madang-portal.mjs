import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { connector } from './connector.mjs';
import { madangClient, origin, transport } from './http.mjs';
import { claimDirectory, Failure, initJournal, openJournal, secret } from './storage.mjs';

function configuration(args) {
  const [flag, file, command = 'run', ...extra] = args;
  if (flag !== '--config' || !file || extra.length || !['init', 'run', 'replay', 'compare'].includes(command)) {
    throw new Failure('usage: node connectors/portal/madang-portal.mjs --config FILE [init|run|replay|compare]');
  }
  if (Number(process.versions.node.split('.')[0]) < 22 || !process.getuid) {
    throw new Failure('node_22_on_unix_required');
  }
  const path = resolve(file);
  let config;
  try {
    config = JSON.parse(readFileSync(path, 'utf8'));
  } catch {
    throw new Failure('bad_config');
  }
  const fields = ['connection', 'madangUrl', 'portalUrl', 'madangTokenFile', 'portalKeyFile', 'stateDir'];
  if (!config || Object.keys(config).length !== fields.length ||
      fields.some(name => typeof config[name] !== 'string' || !config[name] || config[name].includes('\0')) ||
      !/^[a-zA-Z0-9_-]{1,80}$/.test(config.connection)) {
    throw new Failure('bad_config');
  }
  const relative = name => resolve(dirname(path), config[name]);
  return {
    command, connection: config.connection,
    madangUrl: origin(config.madangUrl, true), portalUrl: origin(config.portalUrl),
    stateDir: relative('stateDir'), tokenFile: relative('madangTokenFile'), keyFile: relative('portalKeyFile'),
  };
}

async function main(args) {
  const config = configuration(args);
  const token = secret(config.tokenFile);
  const key = secret(config.keyFile);
  if (config.command === 'init') {
    initJournal(config.stateDir, config.connection);
    console.log('initialized');
    return;
  }
  const lock = await claimDirectory(config.stateDir);
  try {
    const journal = openJournal(lock.dir, config.connection);
    try {
      const commands = connector({
        madang: madangClient(transport(config.madangUrl, token, true), journal.state),
        portal: transport(config.portalUrl, key),
        journal,
        report: result => console.log(result),
      });
      await commands[config.command]();
    } finally {
      journal.close();
    }
  } finally {
    lock.release();
  }
}

try {
  await main(process.argv.slice(2));
} catch (error) {
  const fileErrors = {
    ENOENT: 'required_file_missing',
    EEXIST: 'state_directory_exists',
    ELOOP: 'symbolic_link_refused',
    EACCES: 'file_access_denied',
    EPERM: 'file_access_denied',
  };
  console.error(error instanceof Failure ? error.message : fileErrors[error.code] ?? 'connector_error');
  process.exitCode = 1;
}
