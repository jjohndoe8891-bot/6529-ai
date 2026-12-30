import { browser } from './browser.js';
const setup = `
 const {championsSection:c} = await import('./provider-champions.js');
 const champ = {address:'0xc',name:'Alpha',state:'running',unlocked:true,charterText:'',charterSha256:'x',charterVersion:1,everyMinutes:60,model:'m',wakes:0,charter:{purpose:'old',sources:[],stores:[{name:'notes'}],limits:{payees:[],dailyCap:'1'}}};
 routes['/champions'] = {dataFolder:true,champions:[champ],models:[],chain:{on:false},limits:{champions:5}};
 routes['/champions/0xc'] = champ;
 routes['POST /champions/0xc/charter'] = {};
 const press = async text => { button(text).click(); await c.load(box,ctx); };
 await c.load(box,ctx); await press('Open'); await press('Change it');
 type(q('#champion-purpose'),'edited');
`;
const save = `
 button('Save the charter').click(); await settle();
 return calls.find(([k])=>k==='POST /champions/0xc/charter')[1].charter.purpose;
`;
browser('Save posts the edited purpose',setup+save,'edited');
browser('Making another champion cannot replace the purpose sent by Save',setup+`
 await press('Make a champion');
 const fields = document.querySelectorAll('#champion-purpose');
 if (fields.length > 1) type(fields[1],'new champion');
`+save,'edited');
