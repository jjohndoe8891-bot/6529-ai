import { browser } from './browser.js';
const setup = `
 const model = name => ({name,inputs:['text'],outputs:['text'],engines:['e'],totalBytes:1,licenseClass:'open',conditions:0,filesCid:'c',manifestCid:'m',onDisk:true});
 routes['/registry'] = {data:[model('one'),{...model('two'),onDisk:false,fetch:{state:'fetching',bytes:0}}],index:'i'};
 let done;
 routes['POST /registry/one/serve'] = () => new Promise(resolve => done=resolve);
 await show('models');
 button('Serve here').click(); await settle();
 const reply = async code => { done({refused:true,error:{code,message:'refused'}}); await settle(); };
`;
browser('Model follow keeps an existing question',setup+`
 await reply('does_not_fit'); await tick(3000); return !!button('Serve anyway');
`,true);
browser('Model follow keeps a late question',setup+`
 await tick(3000); await reply('does_not_fit'); return !!button('Serve anyway');
`,true);
browser('Model follow keeps an action error',setup+`
 await reply('bad_request'); await tick(3000); return !!q('.keyitem [role=alert]');
`,true);
