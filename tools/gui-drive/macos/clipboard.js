// clipboard.js save FILE | restore FILE | text: keeps the user's general pasteboard (every item
// and type, as bytes) across a test that writes to it (Copy Report), and prints its text.
// osascript -l JavaScript clipboard.js save /tmp/x.plist
ObjC.import('AppKit');
function run(argv) {
    const pb = $.NSPasteboard.generalPasteboard;
    if (argv[0] === 'text') {
        return ObjC.unwrap(pb.stringForType($.NSPasteboardTypeString)) || '';
    }
    const file = argv[1];
    if (argv[0] === 'save') {
        const items = pb.pasteboardItems;
        const out = $.NSMutableArray.array;
        for (let i = 0; i < items.count; i++) {
            const it = items.objectAtIndex(i);
            const d = $.NSMutableDictionary.dictionary;
            const types = it.types;
            for (let j = 0; j < types.count; j++) {
                const t = types.objectAtIndex(j);
                const data = it.dataForType(t);
                if (data && !data.isNil()) d.setObjectForKey(data, t);
            }
            out.addObject(d);
        }
        out.writeToFileAtomically(file, true);
        return 'saved ' + items.count + ' item(s)';
    }
    if (argv[0] === 'restore') {
        const arr = $.NSArray.arrayWithContentsOfFile(file);
        pb.clearContents;
        const objs = $.NSMutableArray.array;
        for (let i = 0; i < arr.count; i++) {
            const d = arr.objectAtIndex(i);
            const it = $.NSPasteboardItem.alloc.init;
            const keys = d.allKeys;
            for (let j = 0; j < keys.count; j++) {
                const k = keys.objectAtIndex(j);
                it.setDataForType(d.objectForKey(k), k);
            }
            objs.addObject(it);
        }
        pb.writeObjects(objs);
        return 'restored ' + arr.count + ' item(s)';
    }
}
