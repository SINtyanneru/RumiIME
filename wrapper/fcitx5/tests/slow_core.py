import sys, struct, json, time
def read_frame():
    hdr = sys.stdin.buffer.read(4)
    if len(hdr) < 4: return None
    n = struct.unpack('>I', hdr)[0]
    return json.loads(sys.stdin.buffer.read(n))
def write_frame(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(struct.pack('>I', len(body)) + body)
    sys.stdout.buffer.flush()
while True:
    msg = read_frame()
    if msg is None: break
    if msg.get('type') == 'hello':
        write_frame({'type':'hello_ack','protocol':1,'name':'slow','version':'0'})
    elif msg.get('type') == 'key':
        time.sleep(5)
        write_frame({'type':'key_result','id':msg['id'],'consumed':True,'actions':[]})
