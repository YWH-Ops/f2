# -*- coding: utf-8 -*-
"""从 _peek/dbtask.dis（DB_task.js 反汇编）提取任务表 → data/task.txt。

dis 操作数序：值表达式在前，`initprop "field"` 在后（弹栈配对）；
行对象结构 = [key 值] newinit → 字段… → endinit → initelem。

输出格式（制表符分隔）：
  task <task_id> <task_type> <priority> <follow_tasks> <pre_renown> <conditions> <rewards>
  name <task_id> <QuestTitel_key>
  desc <task_id> <QuestDes_key>
  cond <task_id> <QuestTar_key>
"""
import re, sys, io

SRC = r"E:\f2\fanby\_peek\dbtask.dis"
DST = r"E:\f2\fanby\server\data\task.txt"

VAL = re.compile(r'^(uint16|int8|int32|uint24)\s+(\d+)$')
FLAG = re.compile(r'^(one|zero)$')
STR = re.compile(r'^string\s+"(.*)"\s*$')

def main():
    lines = io.open(SRC, encoding="utf-8", errors="replace").read().splitlines()
    depth = 0
    pending = None        # 上一个值表达式
    cur_key = None        # 外层元素 key
    cur_row = None        # 当前行 dict
    tasks = {}
    for raw in lines:
        ln = raw.strip()
        if not ln or ln.startswith(';') or ln.startswith('loc_'):
            continue
        # 去掉 "loc op" 前缀（十六进制地址 + 操作符）
        m = re.match(r'^[0-9A-Fa-f]{4,6}\s{2}(.*)$', ln)
        if m:
            ln = m.group(1).strip()
        if ln == 'retrval' or ln == 'return' or ln.startswith('loophead'):
            continue
        if ln.startswith('defvar') or ln.startswith('bindname'):
            continue
        if ln == 'main':
            continue
        m = re.match(r'^newinit\s+(\d+)$', ln)
        if m:
            depth += 1
            if depth == 2:
                cur_key = pending
                pending = None
                cur_row = {}
            continue
        if ln.startswith('endinit'):
            depth -= 1
            if depth == 1 and cur_key is not None:
                tasks[cur_key] = cur_row
                cur_key = None
                cur_row = None
            continue
        if ln.startswith('initelem'):
            # initelem 只是完成一个元素赋值，不改变 newinit/endinit 的深度
            pending = None
            continue
        if ln.startswith('moreiter') or ln.startswith('iter') or ln.startswith('iternext'):
            continue
        m = VAL.match(ln)
        if m:
            pending = int(m.group(2))
            continue
        m = FLAG.match(ln)
        if m:
            pending = 1 if m.group(1) == 'one' else 0
            continue
        m = STR.match(ln)
        if m:
            pending = m.group(1)
            continue
        m = re.match(r'^initprop\s+"([^"]+)"$', ln)
        if m and cur_row is not None and pending is not None:
            cur_row[m.group(1)] = pending
            pending = None
            continue
        # 其它指令（getprop/setprop 等）只出现在方法体里，遇到即跳出表区
        if ln in ('pop', 'dup', 'swap') or ln.startswith(('getprop', 'setprop', 'callprop')):
            pending = None
            continue
    print("parsed tasks:", len(tasks))
    if not tasks:
        sys.exit("no tasks parsed")
    out = []
    tdist = {}
    for tid in sorted(tasks):
        t = tasks[tid]
        ttype = t.get("task_type", 0)
        tdist[ttype] = tdist.get(ttype, 0) + 1
        out.append("task\t{}\t{}\t{}\t{}\t{}\t{}\t{}".format(
            tid, ttype, t.get("priority", 0),
            t.get("follow_tasks", ""), t.get("pre_condition_renown", 0),
            t.get("conditions", ""), t.get("rewards", "")))
        for tag, field in (("name", "task_name"), ("desc", "description"), ("cond", "condition_name")):
            if t.get(field):
                out.append("{}\t{}\t{}".format(tag, tid, t[field]))
    io.open(DST, "w", encoding="utf-8", newline="\n").write("\n".join(out) + "\n")
    print("task_type 分布:", dict(sorted(tdist.items())))
    print("written:", DST)

if __name__ == "__main__":
    main()
