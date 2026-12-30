// Exercise wrapping and both scrollbar axes without touching the user's session.
import {execFileSync, spawn} from 'node:child_process';
import {setTimeout as wait} from 'node:timers/promises';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root = fs.mkdtempSync(path.resolve('target/qa/wrap-'));
console.log('Wrap check', root);
fs.mkdirSync(path.join(root, 'violet'));
fs.writeFileSync(path.join(root, 'violet/settings.toml'), 'theme = "dark"\n');
const env = {...process.env, XDG_CONFIG_HOME:root, XDG_STATE_HOME:root, XDG_RUNTIME_DIR:root,
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json', VIOLET_TRACE:'1'};
delete env.WAYLAND_DISPLAY;
const x = (...args) => execFileSync('xdotool',args,{encoding:'utf8'}).trim();
const key = async k => { x('key','--clearmodifiers',k); await wait(190); };
const current = process.env.VIOLET_BINARY || 'target/release/violet';
const expressions = [
    '文字与公式', '',
    'H    $P$    H    $P(x,y)$    H    $P$    H',
    '中    $P$    中    $P(x,y)$    中    $(x,y)$    中',
    'H    $f$    H    $f(x)$    H    $x$    H',
    'H    $x$    H    $(x,y)$    H    $y$    H',
    'H    $P（x，y）$    H    $P(x,y)$    H',
].join('\n');
const note = ['H  $\\sigma$  H  $z$  H  $X$  H    $(x,y)$    中', '- $\\sigma$ **小**：去噪弱，能检测到细微边缘。',
    '    - '+'边缘检测器 Canny 使用高斯滤波和梯度，'.repeat(14), '尾行'].join('\n');
const matrix = '$A=\\begin{pmatrix}1&2\\\\3&4\\end{pmatrix}$';
const flow = [
    '段落与表格', '',
    '甲'.repeat(56)+matrix+'乙'.repeat(68), '',
    '| 项 | 表达式 | 说明 |',
    '| --- | :---: | --- |',
    '| 坐标 | $P(x,y)$ | 一个点在平面中的坐标 |',
    '| 变换 | $F(P(x,y))=Q(a,b)$ | 字母、括号、逗号和下伸笔画 |',
    '| 输入 | $P（x，y）$ | 中文输入法 |',
].join('\n');

// Violet saves by atomic replacement. Wait for that replacement before
// comparing bytes, even on a busy workstation.
async function save(file) {
    const before=fs.statSync(file).ino;
    await key('ctrl+s');
    for(let n=0;n<160;n++) {
        if (fs.statSync(file).ino!==before) return fs.readFileSync(file,'utf8');
        await wait(20);
    }
    throw Error('No atomic save observed for '+path.basename(file));
}

function inkGroups(pixels, top, width, separation=2) {
    // Include both tips of the delimiters even when a CJK run raises the
    // line ascent. Reject a clipped measurement instead of comparing it.
    const height=31;
    const data = pixels(width+'x'+height+'+8+'+top);
    const groups = [];
    for (let col=0;col<width;col++) {
        let upper = height, bottom = -1;
        for (let y=0;y<height;y++) {
            const i=3*(y*width+col);
            // Count neutral text, not the orange insertion caret.
            if (data[i]>110 && data[i+2]>110) {
                upper=Math.min(upper,y);
                bottom=y;
            }
        }
        if (bottom<0) continue;
        assert(upper>0 && bottom<height-1, 'clipped glyph at row '+top);
        if (!groups.length || col>groups.at(-1).end+separation) groups.push({start:col,upper,bottom});
        groups.at(-1).upper=Math.min(groups.at(-1).upper,upper);
        groups.at(-1).end=col;
        groups.at(-1).bottom=Math.max(groups.at(-1).bottom,bottom);
    }
    return groups;
}

// At this font size the 0.05556 em between the descender and a normal
// parenthesis in Computer Modern is visible as one pixel. Scripts and
// oversized delimiters have different metrics and are tested separately.
function checkCoordinate(tuple, base) {
    assert.equal(tuple.length,5,'expected (x,y)');
    const [left,x,comma,y,right] = tuple;
    const clearance=right.bottom-y.bottom;
    assert(clearance>=1, 'right parenthesis minus y bottom in pixels: '+clearance);
    assert(right.bottom>comma.bottom, 'comma extends through the parenthesis');
    assert(Math.abs(x.bottom-base.bottom)<=1, 'x moved off the text baseline');
    assert(Math.abs(x.upper-y.upper)<=1, 'inconsistent x-height inside coordinates');
    for (const edge of ['upper','bottom'])
        assert(Math.abs(left[edge]-right[edge])<=1, 'mismatched parentheses');
    assert(right.upper<=base.upper && y.bottom>base.bottom, 'missing cap or descender');
    return clearance;
}

// Compare like glyphs on the same line, including when the input used IME
// punctuation. A centered bounding box alone cannot detect a shifted glyph.
function checkMathRuns(pixels) {
    const row = (y, glyphs) => {
        const groups=inkGroups(pixels,y,355,1);
        assert.equal(groups.length,glyphs.length,'unexpected glyph count at '+y);
        const reference=new Map();
        for (const [i,g] of groups.entries()) {
            const glyph=glyphs[i];
            if (glyphs.startsWith('(x,y)', i))
                checkCoordinate(groups.slice(i,i+5), reference.get('P') || reference.get('H'));
            if (!reference.has(glyph)) reference.set(glyph,g);
            for (const edge of ['upper','bottom']) {
                const offset=g[edge]-reference.get(glyph)[edge];
                assert(Math.abs(offset)<=1, glyph+' '+edge+' offset in pixels: '+offset);
            }
        }
        if (reference.has('P') && reference.has('H'))
            for (const edge of ['upper','bottom'])
                assert(Math.abs(reference.get('P')[edge]-reference.get('H')[edge])<=1, 'P and H differ at '+edge);
        return groups;
    };
    row(185,'HPHP(x,y)HPH');
    row(217,'中P中P(x,y)中(x,y)中');
    row(249,'HfHf(x)HxH');
    row(281,'HxH(x,y)HyH');
    const pairs=row(313,'HP(x,y)HP(x,y)H');
    const relative = (start) => pairs.slice(start,start+6).map(g=>
        [g.start-pairs[start].start,g.end-g.start,g.upper,g.bottom]);
    assert.deepEqual(relative(1),relative(8),'full-width and ASCII input rendered differently');
}

async function checkFormulaEdit(file,pixels) {
    const args='(x,y)';
    const source=expressions.split('\n')[2];
    const prefix = () => inkGroups(pixels,185,355,1)[3];
    const before=prefix();
    await key('ctrl+e');
    await key('ctrl+Home');await key('Down');await key('Down');
    x('key','--repeat',String(source.indexOf(args)),'--delay','24','Right',
        'keydown','Shift_L','key','--repeat',String(args.length),'--delay','24','Right','keyup','Shift_L');
    await key('BackSpace');
    assert.equal(await save(file),expressions.replace(args,''));
    await key('ctrl+Home');await key('ctrl+e');await wait(450);
    assert.equal(inkGroups(pixels,185,355,1).length,7,'expected three bare P glyphs');
    assert.deepEqual(prefix(),before,'P moved after removing the arguments');
    await key('ctrl+z');await key('ctrl+Home');
    assert.equal(await save(file),expressions);
    await wait(450);
    assert.deepEqual(prefix(),before,'P moved after undo');
    checkMathRuns(pixels);
}

async function checkNote(id, file, edit, move, shot, pixels) {
    await wait(480);
    shot('live');
    const spacing = () => {
        // Use non-descending symbols and compare to the neighboring H.
        const first=inkGroups(pixels,137,370,1);
        assert(first.length>=9,'missing reference letter, coordinate or formula');
        for (const i of [1,3,5]) {
            const delta=first[i].bottom-first[i+1].bottom;
            assert(Math.abs(delta)<=1,'inline formula baseline offset in pixels: '+delta);
        }
        const clearance=checkCoordinate(first.slice(7,-1),first[6]);
        const groups=inkGroups(pixels,169,120);
        assert(groups.length>=3,'missing list marker, formula or adjacent text');
        const gap=groups[2].start-groups[1].end-1;
        assert(gap>=3 && gap<=13, 'unexpected gap after inline sigma: '+gap);
        return {gap,clearance};
    };
    const metrics=spacing();
    await key('ctrl+shift+e');
    assert.deepEqual(spacing(),metrics);
    await key('ctrl+shift+e');
    await key('ctrl+e');
    const paragraph=note.indexOf('    - '), tail=note.indexOf('尾行');
    const start = async () => {
        await key('ctrl+Home'); await key('Down'); await key('Down');
    };
    const afterDown = async () => {
        await start(); await key('Down');
        return edit();
    };
    const wide=await afterDown();
    assert(wide>paragraph && wide<tail, 'Markdown source must wrap by default');
    x('windowsize',id,'600','630');await wait(300);
    const narrow=await afterDown();
    assert(narrow>paragraph && narrow<wide, 'source did not reflow on resize');
    shot('source');
    assert(!pixels('45x18+65+197').some(c=>c>120),'wrapped text lost list indent');
    assert(pixels('50x18+125+197').some(c=>c>120),'missing continuation');
    x(...move(65,205),'click','1');await wait(160);
    assert.equal(await edit(),narrow, 'click at continuation start');
    await start();await key('shift+Down');await key('x');
    assert.equal(await save(file),note.slice(0,paragraph)+'x'+note.slice(narrow));
    await key('ctrl+z');
    assert.equal(await save(file),note);
    await key('alt+z');
    await key('ctrl+e');await key('ctrl+e');
    assert.equal(await afterDown(),tail,'explicit wrap override lost');
    await key('alt+z');
    assert.equal(await afterDown(),narrow);
    console.log('PASS inline sigma gap',metrics.gap,'px, y clearance',metrics.clearance,'px and source wrap, resize, click, replace, undo and toggle');
}

// Locate the text in the left margin, independently of formula height, and
// measure each visual line. The two middle rows straddle the matrix.
function checkFlow(pixels) {
    const data=pixels('26x560+16+128');
    const bands=[];
    for (let y=0;y<560;y++) {
        const row=data.subarray(y*78,(y+1)*78);
        if (!row.some((c,i)=>i%3===0 && c>110 && row[i+2]>110)) continue;
        if (!bands.length || y+128>bands.at(-1).end+4) bands.push({top:y+128});
        bands.at(-1).end=y+128;
    }
    assert.equal(bands.length,10,'expected title, five wrapped lines and four table rows');
    const center=i=>Math.round((bands[i].top+bands[i].end)/2);
    for (const i of [1,4])
        assert(Math.abs(center(i+1)-center(i)-32)<=1,'matrix enlarged an unrelated line');
    assert(center(4)-center(2)>72,'missing space above or below matrix');
    // The expression column consists only of math. It should have enough
    // space for the long expression at the same type size as the short one.
    const cells=i=>inkGroups(pixels,center(i)-15,520,18);
    const short=cells(7),long=cells(8),ime=cells(9);
    for (const row of [short,long,ime]) assert.equal(row.length,3,'missing table column');
    const width=g=>g.end-g.start+1;
    assert(width(long[1])>=140,'table scaled a formula despite available space');
    assert(Math.abs(width(short[1])-width(ime[1]))<=1,'table punctuation width');
    assert(Math.abs(short[1].bottom-long[1].bottom)<=1,'table baseline mismatch');
    // Count visible ideographs backwards from the known paragraph end.
    const tail=[4,5].reduce((n,i)=>n+inkGroups(pixels,center(i)-15,527,1).length,0);
    assert(tail>27 && tail<54,'expected two trailing lines of text');
    return {center,long,startOfFourth:flow.indexOf('\n\n|')-tail};
}

// Identical labels and math can reuse glyphs, but their destinations and
// source ranges must come from the tab that owns the current projection.
async function checkTabTargets() {
    const dir=fs.mkdtempSync(path.join(root,'revisit-'));
    fs.mkdirSync(path.join(dir,'violet'));
    fs.writeFileSync(path.join(dir,'violet/settings.toml'),'width="full"\nrestore_session=false\n');
    const targets=['a.txt','longer-name.txt'].map(t=>path.join(dir,t));
    const notes=targets.map((file,i)=>{
        fs.writeFileSync(file,'target\n');
        const note=path.join(dir,'note-'+i+'.md');
        fs.writeFileSync(note,'记录\n\n[当前文档]('+path.basename(file)+') $P(x,y)$\n');
        return note;
    });
    const read=file=>fs.readFileSync(file,'utf8');
    const original=notes.map(read);
    const app=spawn(path.resolve(current),notes,{cwd:dir,env:{...env,
        XDG_CONFIG_HOME:dir, XDG_STATE_HOME:dir, XDG_RUNTIME_DIR:dir}});
    let log='';
    for(const stream of [app.stdout,app.stderr]) stream.on('data',b=>log+=b);
    try {
        for(let i=0;i<100 && (log.match(/buffer ready/g)||[]).length<2;i++) await wait(60);
        assert.equal((log.match(/buffer ready/g)||[]).length,2);
        const id=x('search','--onlyvisible','--pid',String(app.pid)).split('\n')[0];
        x('windowfocus',id,'windowsize',id,'850','620');
        await key('ctrl+b');await wait(420);
        // Learn which note opened first without relying on asynchronous I/O order.
        await key('ctrl+Home');await key('q');await key('ctrl+s');await wait(250);
        const first=notes.findIndex(n=>read(n).startsWith('q'));
        assert(first>=0);
        await key('ctrl+z');await save(notes[first]);
        assert.deepEqual(notes.map(read),original);
        for(let i=0;i<3;i++) await key('ctrl+Tab');
        await wait(250);
        x('mousemove','--window',id,'35','198','keydown','ctrl','click','1','keyup','ctrl');
        for(let i=0;i<80 && (log.match(/buffer ready/g)||[]).length<3;i++) await wait(60);
        assert.equal((log.match(/buffer ready/g)||[]).length,3,'link did not open a target');
        await key('ctrl+Home');await key('z');
        const file=targets[1-first];
        assert.equal(await save(file),'ztarget\n');
        assert.equal(read(targets[first]),'target\n');
        await key('ctrl+z');
        assert.equal(await save(file),'target\n');
        assert.deepEqual(notes.map(read),original);
        console.log('PASS identical link labels and formulas open the current tab target');
    } finally {
        if (app.exitCode===null) app.kill();
    }
}

async function check(name, value, long, benchmark) {
    const file = path.join(root, name);
    const markdown = name.endsWith('.md');
    const original = markdown ? value : JSON.stringify({content:value, tail:'END'});
    fs.writeFileSync(file, original);
    const app = spawn(path.resolve(benchmark || current), [file], {env,cwd:root});
    let logs = '';
    for (const stream of [app.stdout,app.stderr]) stream.on('data', b => logs += b);
    try {
        for(let i=0; i<100 && !logs.includes('editor ready') && app.exitCode===null; i++) await wait(65);
        assert(logs.includes('editor ready'),logs.slice(-500));
        const id = x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        x('windowfocus', id, 'windowsize', id, '1020', '896');
        await key('ctrl+b');
        const move = (a,b) => ['mousemove','--window',id,String(a),String(b)];
        const frames = () => [...logs.matchAll(/viewport shaped=(\d+) grids=\d+ paint_us=(\d+)/g)]
            .map(m=>m.slice(1).map(Number));
        if (benchmark) {
            await wait(600);
            logs = '';
            x(...move(600,320),'keydown','Shift_L','click','--repeat','80','--delay','50','5','keyup','Shift_L');
            await wait(400);
            const samples = frames();
            const times = samples.map(([,us])=>us).sort((a,b)=>a-b);
            assert(times.length>=70,`Too few frames: ${times.length}`);
            console.log(benchmark, 'frames', times.length, 'shaped', samples.reduce((n,[s])=>n+s,0),
                'median/us', times[times.length>>1], 'p99/us', times[Math.ceil(times.length*.99)-1]);
            return;
        }
        const drag = async (a,b,c,d) => {
            x(...move(a,b),'mousedown','1','sleep','0.12',...move(c,d),'sleep','0.18','mouseup','1');
            await wait(200);
        };
        const shot = label => execFileSync('import',['-window',id,path.join(root,`${name}-${label}.png`)]);
        const pixels = box => execFileSync('import',['-window',id,'-crop',box,'-depth','8','rgb:-']);
        const edit = async () => {
            await key('q');
            const edited = await save(file);
            const at = edited.indexOf('q');
            assert(at>=0 && edited.slice(0,at)+edited.slice(at+1)===original, `unexpected edit at ${at}`);
            await key('ctrl+z');
            assert.equal(await save(file),original);
            return at;
        };
        if (name==='math.md') {
            await checkNote(id,file,edit,move,shot,pixels);
            return;
        }
        if (name==='expressions.md') {
            await wait(600);
            shot('live');
            checkMathRuns(pixels);
            await key('ctrl+shift+e');
            shot('read');
            checkMathRuns(pixels);
            await key('ctrl+shift+e');
            assert.equal(fs.readFileSync(file,'utf8'),expressions);
            await checkFormulaEdit(file,pixels);
            console.log('PASS P, f, x, y and parentheses in live and reading, edit and undo');
            return;
        }
        if (name==='flow.md') {
            x('windowsize',id,'550','800');
            await wait(800);
            shot('live');
            checkFlow(pixels);
            await key('ctrl+shift+e');
            shot('read');
            checkFlow(pixels);
            await key('ctrl+shift+e');
            x('windowsize',id,'900','800');await wait(260);
            x('windowsize',id,'550','800');await wait(300);
            const {center,long,startOfFourth}=checkFlow(pixels);
            // Navigate from ordinary text across the tall line, and verify
            // the actual source offset by inserting, saving and undoing.
            x(...move(16,center(2)),'click','1');
            await key('Down');await key('Down');
            assert.equal(await edit(),startOfFourth,'navigation across the matrix');
            await key('ctrl+Home');
            x(...move(8+long[2].start,center(8)),'click','1');await wait(190);
            assert.equal(await edit(),flow.indexOf('字母'));
            console.log('PASS per-line spacing, matrix navigation, table formula widths and cell editing');
            return;
        }
        if (markdown) {
            // At this fractional line height the old repeated y += height skipped line three.
            x('windowsize',id,'755','600');
            await key('ctrl+shift+e'); await wait(300);
            const body = () => pixels('710x220+24+133');
            const initial = body();
            x(...move(50,236),'click','1'); await wait(220);
            assert(initial.equals(body()), 'entering a paragraph gap moved text');
            await drag(14,149,15,350);
            const selected = body();
            const edge = pixels('1x209+740+133');
            assert.equal(edge.length,209*3);
            assert(!selected.equals(initial) && edge.subarray(3).equals(edge.subarray(0,-3)),
                'missing or double-painted selection band');
            await drag(15,350,14,149);
            assert(selected.equals(body()), 'reverse selection changed layout');
            console.log('PASS wrapped Markdown selection and stable paragraph gaps');
            return;
        }
        await wait(350); shot('start');
        if (!long) {
            await key('Next');
            assert(await edit()>1000, 'PageDown should move within a wrapped line');
            await key('Home'); await drag(1015,120,1015,870); shot('bottom');
            x('windowsize',id,'1360','896'); await wait(300); shot('resized');
            x('windowsize',id,'1020','896'); await wait(300);
            x(...move(120,150),'click','1'); await wait(180);
            assert(await edit()>original.length/3, 'vertical drag');
            await key('Home'); await key('alt+z');
        }
        shot('unwrapped');
        x(...move(504,866),'click','1'); await wait(190); shot('middle');
        x(...move(530,125),'click','1'); await wait(180);
        assert(Math.abs(await edit()-original.length/2)<100,'horizontal track click');
        await drag(504,866,0,866);
        await drag(10,866,1016,866); shot('right');
        x(...move(1006,125),'click','1'); await wait(180);
        const at = await edit();
        assert.equal(at,original.length, 'horizontal drag should reach the last character');
        await key('Home'); await key('End'); shot('end');
        assert.equal(await edit(),original.length);
        await key('End');
        logs = '';
        x(...move(600,320),'keydown','Shift_L','click','--repeat','5','--delay','90','4','keyup','Shift_L');
        await wait(220); shot('back');
        const samples = frames();
        assert(samples.length && samples.every(([s])=>s===0),'unexpected reshaping');
        x(...move(1006,125),'click','1'); await wait(180);
        assert(await edit()<original.length,'reverse wheel from end');
        console.log('PASS',name, Buffer.byteLength(original),'bytes, end offset', at);
    } catch (error) {
        console.error(logs.slice(-1300));
        if (app.exitCode===null && !app.signalCode) {
            try {
                const id=x('search','--onlyvisible','--pid',String(app.pid)).split('\n')[0];
                execFileSync('import',['-window',id,path.join(root,name+'-failure.png')]);
            } catch (capture) { console.warn('Unable to capture failed state:',capture.message); }
        }
        throw error;
    } finally {
        if(app.exitCode===null) app.kill();
    }
}
if (process.env.VIOLET_COMPARE) {
    const data = Array.from({length:50000}, (_,i)=>`中文字符${i},`).join('');
    const old = process.env.VIOLET_COMPARE;
    for (const binary of [old,current,current,old]) await check('scroll.jsonl',data,true,binary);
} else {
    await check('sample.json', '0123456789'.repeat(950), false);
    await check('wide.jsonl', '中文字符0123456789'.repeat(5000)+'测试'.repeat(300), true);
    fs.writeFileSync(path.join(root,'violet/settings.toml'),'theme = "dark"\nwidth = "full"\n');
    await check('expressions.md',expressions,false);
    await check('flow.md',flow,false);
    await check('math.md',note,false);
    await checkTabTargets();
    fs.writeFileSync(path.join(root,'violet/settings.toml'),
        'theme = "dark"\nwidth = "full"\n[fonts]\nserif = "Violet Sans SC"\nline_height = 1.682\n');
    await check('selection.md', ('中文折行'.repeat(21)+' `inline`\n\n').repeat(2)+'尾行', false);
}
