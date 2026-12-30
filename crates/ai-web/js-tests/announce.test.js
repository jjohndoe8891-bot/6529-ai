import { browser } from './browser.js';
for (const refused of [false,true]) {
  browser(refused ? 'Refused announce change restores switch' : 'Accepted announce change keeps switch on', `
    const {ipfsSection} = await import('./provider-ipfs.js');
    routes['/ipfs'] = {state:'running',announce:false,fromPage:true,storageGb:1,port:1,models:[],other:[],storedBytes:0,freeBytes:1};
    routes['POST /ipfs/settings'] = {refused:${refused},error:{message:'refused'}};
    await ipfsSection.load(box,ctx);
    const sw = q('[role=switch]'); sw.click(); await settle();
    return [calls.at(-1),sw.getAttribute('aria-checked'),sw.classList.contains('on')];
  `,[['POST /ipfs/settings',{announce:true}],String(!refused),!refused]);
}
