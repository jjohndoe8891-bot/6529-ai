import { browser } from './browser.js';
const setup = `
 const {chainCards} = await import('./provider-chain.js');
 routes['/chain'] = {api:'x',ruleVersion:1,runs:{channels:true}};
 routes['/chain/wallet'] = {exists:true,unlocked:true,address:'0xa',setup:{steps:[]}};
 routes['/chain/providers'] = {runs:true,providers:[{number:1,account:'0xb',keys:[],contact:[]}]};
 routes['/chain/models'] = {runs:false}; routes['/chain/channels'] = null;
 routes['POST /chain/wallet/send'] = {};
 box.append(...await chainCards(null,ctx));
 const pick = q('#chain-open-to'); pick.value='0xb'; pick.dispatchEvent(new Event('change'));
 type(q('#chain-open-amount'),'1');
`;
for (const days of ['2','0','abc','']) {
  browser('Open channel with days '+JSON.stringify(days),setup+`
    type(q('#chain-open-days'),${JSON.stringify(days)});
    button('Open the channel').click(); await settle();
    return calls.filter(([k])=>k==='POST /chain/wallet/send').map(([,b])=>b.days);
  `,days==='2' ? [2] : []);
}
