FROM quay.io/jupyter/minimal-notebook:lab-4.6.6@sha256:a03102ca3d8ebd96984821404d769b46a69126997ae013de2af9242765c62342
COPY images/requirements.txt /tmp/requirements.txt
RUN pip install --no-cache-dir -r /tmp/requirements.txt \
    && jupyter labextension disable "@jupyterlab/apputils-extension:announcements"  # no news fetched
# New examples are copied to work/examples at start; existing files, and your edits, are kept.
COPY notebooks /opt/examples
USER root
RUN printf '%s\n' 'mkdir -p "$HOME/work/examples" && cp -r --update=none /opt/examples/. "$HOME/work/examples/"' \
    > /usr/local/bin/before-notebook.d/50-examples.sh
USER ${NB_UID}
