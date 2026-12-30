import { browser } from './browser.js';

const machine = `
  offers.territory = ['DE'];
  routes['/network'] = {enabled:false};
  routes['/status'] = {engines:[], machine:{...offers.machine,cpu:{cores:1,physical_cores:1,missing_features:[]},memory_bytes:1,virtualization:{}},version:'1',mode:'local',uptimeSeconds:1,pid:1};
  await show('machine');
  const input = q('#territory-input');
`;
browser('Idle Machine refreshes status', machine + `
  await tick(10000);
  return [q('#territory-input').value, calls.filter(([k]) => k === '/status').length];
`, ['DE', 2]);
browser('Machine poll keeps a blurred territory draft', machine + `
  type(input,'FR, CH'); await tick(10000);
  return q('#territory-input').value;
`, 'FR, CH');
