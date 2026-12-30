import { browser } from './browser.js';
const setup = `
 const {sessionsSection:s} = await import('./provider-sessions.js');
 const session = {id:'a',state:'running',offer:'vm',policy:{allow:[]},routes:[],net:{guest_ip:'1'},proxy:'p',record:{kind:'work',backend:'gvisor',run_ms:1,image_digest:'d',checkpoints:[],limits:{cpu_millis:1000,memory_bytes:1,disk_bytes:1,pids:1}}};
 routes['/vm/sessions'] = {data:[session]};
 routes['/vm/suspended'] = routes['/vm/images'] = {data:[]};
 let done;
 routes['POST /vm/sessions/a/exec'] = () => new Promise(resolve => done = resolve);
 await s.load(box,ctx);
 const input = q('#session-cmd-a'); type(input,'sleep 9'); input.form.requestSubmit(); await settle();
`;
const finish = `
 done({code:0,stdout:'',stderr:''}); await settle();
 return [input.form.textContent.includes('$ sleep 9'), input.value];
`;
browser('Run clears the submitted command',setup+finish,[true,'']);
browser('Run labels output with the submitted command and keeps new typing',setup+`type(input,'ls /next');`+finish,[true,'ls /next']);
