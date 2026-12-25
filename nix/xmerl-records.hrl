%% Public XML data layouts observed through Record.extract_all/1 on OTP 28.
%% This interface excludes scanner internals and executable macros.
-record(xmlDecl, {vsn, encoding, standalone, attributes}).
-record(xmlAttribute, {name, expanded_name = [], nsinfo = [], namespace = [],
                       parents = [], pos, language = [], value, normalized}).
-record(xmlNamespace, {default = [], nodes = []}).
-record(xmlNsNode, {parents = [], pos, prefix, uri = []}).
-record(xmlElement, {name, expanded_name = [], nsinfo = [],
                     namespace = {xmlNamespace, [], []}, parents = [], pos,
                     attributes = [], content = [], language = [], xmlbase = [],
                     elementdef = undeclared}).
-record(xmlText, {parents = [], pos, language = [], value, type = text}).
-record(xmlComment, {parents = [], pos, language = [], value}).
-record(xmlPI, {name, parents = [], pos, value}).
-record(xmlDocument, {content}).
-record(xmlContext, {axis_type = forward, context_node, context_position = 1,
                     nodeset = [], bindings = [], functions = [], namespace = [],
                     whole_document}).
-record(xmlNode, {type = element, node, parents = [], pos = 1}).
-record(xmlObj, {type, value}).
